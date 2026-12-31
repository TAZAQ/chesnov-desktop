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


def bank(x, d):
    # Irregular shoreline, a small bay in front of the pier, two lateral headlands.
    a = x-pier_x
    edge = np.hypot(a*.93, d-100)-50.5
    ripples = .15*np.sin(x*1.41)+.22*np.sin(x*.72+d*.4)
    headlands = 5*np.sin(x*.26+d*.13)+3*np.sin(x*.49-d*.21)+np.cos(x*.93+d*.7)
    return edge + ripples + headlands*smooth(11, 28, np.hypot(a, d-50))


def cove(x, d):
    return np.hypot((x-pier_x)/10.75, (d-49.7)/7.65)+.035*np.sin(1.7*x-.8*d)


def terrain(x, d, path):
    r, at = path
    distance = bank(x, d)
    bay = cove(x,d)
    sand = smooth(1.58, 1.04, bay)
    folds = .57*np.sin(.71*x+.31*d)+.38*np.sin(.56*d-.43*x)+.12*np.cos(x*1.6+d*1.33)
    rough = .009*np.sin(3*x-2*d)+.017*np.cos(1.3*x+2.1*d)+.004*np.sin(5.1*x+5*d)
    # Near the centreline the cross-slope is reduced for comfortable switchbacks.
    grade = mix(d, at, .76*smooth(1.7, .52, r))
    road = np.interp(grade, [22.85, 24.5, 30, 36, 42, 45, 47, 49],
                     [-.30, -.45, -1.6, -2.96, -4.17, -4.65, -4.94, -5.23])
    # Let the final hairpin open into the same gently sloping apron as
    # the beach. The shoulder between the two used to grow a steep ridge.
    apron = smooth(35.5, 41.8, d)*sand
    hills = smooth(.92, 4.9, r)*(1.36+.84*folds+.21*np.sin(d*1.5)) + smooth(4, 25, r)*2.1
    height = road + (hills + .06*smooth(.65, 1.18, r))*(1-apron) + rough
    beach = WATER + distance*.177 + rough*.45
    shore = mix(WATER + np.minimum(.35*distance, 3.6)
                + smooth(.1, 7, distance)*(1.4*folds+.45), beach, sand)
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


def put(key, value):
    items = f.doc.setdefault(key, [])
    items.append(value)
    return len(items)-1


def view(b):
    pos = len(f.blob)
    f.blob.extend(f.pad(b))
    return put("bufferViews", dict(buffer=0, byteLength=len(b), byteOffset=pos))


# Only copy the handful of native meshes and leaf atlases we use, once per GLB.
@lru_cache(None)
def original(name):
    return f.read("nature/"+name)


@lru_cache(None)
def copy_view(name, i):
    doc, data = original(name)
    v = doc["bufferViews"][i]
    start = v["byteOffset"]
    return view(data[start:start+v["byteLength"]])


@lru_cache(None)
def texture(name, i):
    doc, _ = original(name)
    image = doc["images"][doc["textures"][i]["source"]].copy()
    if "bufferView" in image:
        image["bufferView"] = copy_view(name, image["bufferView"])
    return put("textures", dict(source=put("images", image)))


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
        return put("accessors", dict(a, bufferView=copy_view(name, a["bufferView"])))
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


def mesh(name, mat, index, **attrs):
    # Use short indices where possible. Patches at the water's edge share vertices.
    index = np.asarray(index)
    u16 = index.max() < 65536
    idx = np.asarray(index, dtype="<u2" if u16 else "<u4")
    indices = put("accessors", dict(bufferView=view(idx.tobytes()), type="SCALAR",
                                  componentType=5123 if u16 else 5125, count=idx.size))
    attributes = {}
    for key, values in attrs.items():
        a = np.asarray(values, dtype="<f4")
        acc = dict(bufferView=view(a.tobytes()), type="VEC"+str(a.shape[1]),
                   componentType=5126, count=len(a))
        if key == "POSITION":
            acc.update(min=a.min(0).tolist(), max=a.max(0).tolist())
        attributes[key] = put("accessors", acc)
    prim = dict(attributes=attributes, indices=indices, material=mat)
    return put("meshes", dict(name=name, primitives=[prim]))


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
    dd, dx = np.gradient(y, ds, xs)
    normal = np.stack([-dx, np.ones_like(y), dd], -1).reshape(-1, 3)
    normal /= np.linalg.norm(normal, axis=1, keepdims=True)
    pos = np.stack([x,y,-d], -1).reshape(-1, 3)
    n = len(xs)
    v = np.arange(y.size).reshape(y.shape)[:-1, :-1].ravel()
    tri = (v[:,None]+[0,1,n+1, 0,n+1,n]).reshape(-1,3)
    tri = tri[np.any(y.ravel()[tri] > WATER-.48, axis=1)]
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
    moss = mix(moss, np.array([.22,.39,.102]), smooth(2.35,.2,dist)[:,None]*.6)
    wet = smooth(-.12,1.34,dist)
    sand = np.array([.84,.724,.512])*(.37+.63*wet+.032*grain)[:,None]
    moss = mix(moss, earth*.87, smooth(1.13,.97,bay)[:,None])
    uv = np.stack([x,d-6],1)
    def section(name, tris, mat, colour, scale, lift=0):
        used, order = np.unique(tris, return_inverse=True)
        place(mesh(name, mat, order, POSITION=pos[used]+[0,lift,0], NORMAL=normal[used],
                   TEXCOORD_0=uv[used]*scale, COLOR_0=colour[used].clip(0,1)))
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

    # Surround the cove with two broken tree lines. A taller canopy behind fills
    # gaps without needing tufts of undergrowth on the opposite shore.
    trees = []
    for x,d,y,r,b in points(-71,74,start,end,3.4):
        if b < .82 or b > 19 or abs(x) < 11 and d < 56:
            continue
        if d < 43 and abs(x) > 48:
            continue
        size = rnd(.63,1.24) * (1 if b < 10 else 1.24)
        i = rng.choice([64,66,68,72,76,80])
        far = shore and d>49 and np.hypot(x-pier_x,d-53)>19
        if not far or b < 5:
            trees.append((x,d,y,size*.63 if far else size,i))
    # Continue the treeline behind the switchbacks. Space the trunks
    # closest to the water farther apart than the ones along the ridge.
    for x,d,y,r,b in points(-19,20,start,min(end,56),2.02):
        if r < 2.12 or b < 1.0 or abs(x)>11 and b<19 or rng.random()<.105:
            continue
        i = rng.choice([0,2,48]) if r < 3.3 else rng.choice([12,18,20,22,44])
        trees.append((x,d,y,rnd(.67,1.15),i))
    for x,d,y,r,b in points(-12,13,start,min(end,55),2.42):
        if r > 2.45 and b > .5 and rng.random()<.47:
            trees.append((x,d,y,rnd(.5,1.52),60))
    kept = []
    for x,d,y,s,i in trees:
        if d<58 and abs(x)<20:
            gap = 2.5 if d>40 else 1.54
            if any((u-x)**2+(v-d)**2 < gap**2 for u,v in kept):
                continue
            kept.append((x,d))
        # Sample the downhill edge of each root flare, not just its trunk.
        radius = s*({0:.65,2:.83,12:.95,48:.65,60:.25}.get(i,.55 if i<60 else .32))
        u = x+radius*np.sin(np.arange(8)*tau/8)
        v = d+radius*np.cos(np.arange(8)*tau/8)
        base = min(y-.17*s, terrain(u,v,trail(u,v)).min()-.085*s)
        place(template("trees",i), x,base,d,rnd(0,tau),s,s*rnd(.81,1.24),s)

    # Offset the mossy rock faces by their footprint so the walkable strip stays clear.
    for x,d,y,r,b in points(-12,13,start,min(end,54),2.61):
        width = min(r-1.6, rnd(.36,1.46))
        if width>.29 and b>-.82 and rng.random()<.75:
            yaw,scale = rnd(0,tau),rnd(.88,1.65)
            width = min(width, min(np.hypot(a-x,b-d) for a,b,*_ in trees)-.10)
            if width<.25:
                continue
            # Sink each boulder into the low side of its footprint on steep slopes.
            angles = np.arange(8)*tau/8
            u,v = x+width*.88*np.sin(angles), d+width*.88*np.cos(angles)
            base = min(y-width*.18,terrain(u,v,trail(u,v)).min()-.04*width)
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
    for x,d,y,r,b in points(-13,16,start,min(end,51),1.49):
        if 2.14 < r < 7.3 and b > .45 and rng.random()<.58:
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
    for _ in range(195):
        x1 = rng.choice([-1,1])*rnd(1.13,7.36)+pier_x
        stones.append((x1,49.46+rnd(-.93,.34),rnd(.021,.103)))
    pts,indices,colour,normal = [],[],[],[]
    for x,d,radius in stones:
        if (d>=split) != shore:
            continue
        off,angle = len(pts),rnd(0,tau)
        stone = np.array([1.,.945,.84])*rnd(.29,.83)
        colour.append(stone)
        normal.append([0,1,0])
        h = min(.049,radius*.44)
        pts.append([x,d,h])
        for ring in range(2):
            for i in range(6):
                a = angle+tau*i/6
                r = radius*rnd(.85,1.08)
                u,v = cos(a),sin(a)
                up = .94 if ring==0 else .19
                colour.append(stone*(1-ring*.43))
                normal.append([u*(1-up**2)**.5,up,-v*(1-up**2)**.5])
                pts.append([x+r*u,d+r*v*.81, h*.66 if not ring else -.047])
                if not ring:
                    j,k = off+i+1,off+(i+1)%6+1
                    indices.extend([off,j,k,j,j+6,k+6,j,k+6,k])
    x,d,h = np.transpose(pts)
    y = terrain(x,d,trail(x,d))+h
    place(mesh("Patches of gravel",material("paths",0),indices,
               POSITION=np.stack([x,y,-d],1), NORMAL=normal,
               TEXCOORD_0=np.stack([x,d],1)*1.6, COLOR_0=colour))


def tuft(name, tall, cool=False):
    # A bent, tapering blade needs three triangles. Keep roots dark and still.
    pts,idx,uv,bend,normals,colours = [],[],[],[],[],[]
    for _ in range(59 if tall else 41):
        a = rnd(0,tau)
        b = rnd(0,tau)
        rad = rnd(0,.19)
        height = rnd(.42,1.03) if tall else rnd(.10,.28)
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
            x = rad*cos(b)+cos(a)*lean*t*t
            z = rad*sin(b)+sin(a)*lean*t*t
            pts.append([x-w*sin(a),height*t-.119*(1-t)-lean*t**4*.61,z+w*cos(a)])
            uv.append([.5+side*.5,1-t])
            bend.append([t*height*.11,t*height*.07])
            colours.append(tint*(.16+.91*t))
            normals.append([-.60*cos(a),.8,-.60*sin(a)])
        idx.extend(start+i for i in [0,1,3,3,2,0,2,3,4])
    return mesh(name,material("understory",4),idx,POSITION=pts,NORMAL=normals,
                TEXCOORD_0=uv,TEXCOORD_1=bend,COLOR_0=colours)


def grasses(shore):
    grass = tuft("Sweet grass",False)
    dark = tuft("Woodrush",False,True)
    # Along the trail, at the edge of the sand and close to the gently shelving water.
    start, end = (split, 52) if shore else (23.31, split)
    for count, bank_side in [(275 if shore else 550,False),(370 if shore else 0,True)]:
        if not count:
            continue
        if bank_side:
            a = np.array([rnd(0,tau) for _ in range(count)])
            x = pier_x+11.26*np.cos(a)+[rnd(-.85,.85) for _ in a]
            d = 49.7+8.07*np.sin(a)+[rnd(-.67,.67) for _ in a]
        else:
            d = np.array([rnd(start,min(44,end)) for _ in range(count)])
            x = np.interp(d,route[:,1],route[:,0])
            x += [rng.choice([-1,1])*rnd(.76,3.8) for _ in range(count)]
        path = trail(x,d)
        h = terrain(x,d,path)
        for x,d,y,r,b in zip(x,d,h,path[0],cove(x,d)):
            if r>.81 and y>WATER-.06 and b>1.015:
                s = rnd(.57,1.52)
                tuft_mesh = grass if sin(x*1.6+d*2)+rnd(-1.,1.)>-.24 else dark
                place(tuft_mesh,x,y-.024,d,rnd(0,tau),s,s*rnd(.72,1.3),s)


def reeds():
    reed = tuft("Sedges",True)
    dark = tuft("Brook sedges",True,True)
    stem = c.mat("Rush stem","6b7835",0,.89)
    head = c.mat("Reed head","673e20",0,.93)
    f.node = "Reedbed"
    beds = [(-9.8,49.8),(-5.4,49.6),(-3.2,50.4),(-2.2,49.6),(.07,49.93),
            (5.82,49.78),(7.,50.15),(9.42,50.75),(10.7,51.25),(13.85,50.08)]
    x,d = np.transpose([(x+rnd(-.99,.99),d+rnd(-.91,.73)) for x,d in beds for _ in range(24)])
    y = terrain(x,d,trail(x,d))
    for x,d,h in zip(x,d,y):
        if h>WATER+.28 or h<WATER-.42:
            continue
        s = rnd(.41,1.09)
        tuft_mesh = dark if rng.random()<.57 else reed
        place(tuft_mesh,x,h-.03,d,rnd(0,tau),s,s,s)
        if rng.random()<.23 and h>WATER-.29:
            top = h+s*rnd(.83,1.48)
            stem_x = x+rnd(-.17,.17)
            c.tube(stem,(x,h-.06,-d),(stem_x,top+.035,-d),.007,n=4)
            c.tube(head,(stem_x-.12*(stem_x-x),top-.15,-d),
                   (stem_x,top,-d),.017,n=7)


def spruce_atlas():
    # Project layered spruce branch fans to a small alpha atlas. A ridge can then
    # carry a few thousand individually spaced trees with only two faces apiece.
    atlas = Image.new("RGBA", (1536, 640), (26,39,33,0))
    draw = ImageDraw.Draw(atlas)
    for i in range(6):
        x0 = i*256+128
        draw.polygon([(x0-6,637),(x0,11),(x0+6,637)],(51,42,37))
        shape = rnd(.51,.91)
        depth = rnd(.75,.89)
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
    buf = BytesIO()
    atlas.save(buf, "PNG")
    image = put("images", dict(bufferView=view(buf.getvalue()),mimeType="image/png"))
    tex = put("textures", dict(source=image))
    pbr = dict(metallicFactor=0,roughnessFactor=1,baseColorTexture=dict(index=tex))
    return put("materials", dict(name="Distant needles",doubleSided=True,
                                alphaMode="MASK",alphaCutoff=.41,pbrMetallicRoughness=pbr))


def ridge():
    rng.seed(4657)
    mat = spruce_atlas()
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
        top = (13.7+2.35*sin(.095*x+.14*d)+1.55*sin(.14*x-.37*d))*(1-.28*smooth(50,102,r))
        height = top*rnd(.74,1.21)*(.45+.56*smooth(1.15,7,b))
        width = height*rnd(.16,.27)
        shade = np.array([.88,.97,1.])*rnd(.74,1.26)
        k = len(pos)
        idx.extend([k,k+1,k+2,k,k+2,k+3])
        u = rng.randrange(6)
        lean = height*rnd(-.037,.037)
        # Cards stay fixed in world space, facing the cove. Rows parallax and
        # reflect in the lake without a second orientation for the mirrored eye.
        for side,t in [(-1,0),(1,0),(1,1),(-1,1)]:
            dx = width*side+lean*t
            pos.append((x+c*dx,y-.57+height*t,-d+a*dx))
            norm.append((-.28*a,.96,.28*c))
            uv.append(((u+.50+side*.49)/6, .997-.994*t))
            colors.append(shade*(.73+.27*t))
            bend.append((0.,0.))
    place(mesh("Spruce ridge",mat,idx,POSITION=pos,NORMAL=norm,
               COLOR_0=colors,TEXCOORD_0=uv,TEXCOORD_1=bend))


def bake(shore):
    rng.seed(4655+shore)
    c.begin()
    for cache in [copy_view, texture, material, template]:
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
    name = "nature/lake-"+("shore" if shore else "trail")
    f.save(name)
    print(name, len(f.blob), "bytes,", len(f.doc["nodes"]), "nodes")


if __name__ == "__main__":
    bake_grid()
    bake(False)
    bake(True)
