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
# Control points in the source lake mesh before the foreshore translation.
route = np.array([
    (-3.36, 20.4),
    (-3.84, 21.05),
    (-4.11, 21.78),
    (-4.48, 22.66),
    (-5.18, 24.1),
    (-5.3, 25.1),
    (-4.92, 26.14),
    (-3.94, 27.13),
    (1.86, 29.94),
    (2.94, 30.97),
    (3.21, 32.0),
    (2.88, 33.08),
    (1.98, 34.04),
    (-2.87, 36.97),
    (-3.8, 38.03),
    (-4.02, 39.13),
    (-3.66, 40.27),
    (-2.67, 41.3),
    (1.11, 44.41),
    (2.51, 46.23),
    (2.65, 47.7),
    (2.65, 49.),
    (2.65, 55.32),
], float)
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
        n = int(a["type"][-1])
        return np.frombuffer(blob, "<f4", n*a["count"], v["byteOffset"]).reshape(-1, n)
    p = np.vstack([np.column_stack([points(m,k) for k in ("POSITION","COLOR_0","TEXCOORD_0")])
                   for m in doc["meshes"]])
    def row(d):
        r = p[abs(p[:, 2]+d) < .001]
        return r[r[:, 0].argsort()].T
    r = row(22.675)
    return row(22.408)[:2], r[:2], r[3:6], r[6:]


row0, row1, rim, rim_uv = seam()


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
    shore = mix(strand(x)-d, edge, smooth(12,21,np.hypot(a,d-50)))
    # Glacial ridges and their shallow peninsulas run obliquely to the lake basin.
    vein = d+.26*(x+35.)
    scallop = .27*np.sin(.91*x-.21*d) + .42*np.sin(.34*x+.76*d)
    toe = 7.5-np.hypot((x+38)*.307,(vein-94)*.89) + scallop
    finger = 3.65-np.hypot((x+25)*.225,(vein-90)*.89)+scallop*.52
    inlet = 5.-np.hypot((x-34)*.29,(vein-92)) + .66*scallop
    return np.maximum.reduce([shore,toe,finger,inlet])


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
    y1 = 4.1*np.exp(-((x+57)/19)**2-((d-111)/26)**2) + .62*np.exp(-((x+37)/15)**2-((d-89)/10)**2)
    y2 = 4.3*np.exp(-((x-43)/34)**2-((d-121)/19)**2)
    y3 = 29*np.exp(-((x-94)/61)**2-((d-200)/23)**2)+22*np.exp(-((x+94)/62)**2-((d-208)/34)**2) + 9*np.exp(-((x-7)/40)**2-((d-217)/27)**2)
    mass = ((1.25+y1+y2+.65*ridge+.22*folds)*smooth(.0,12,distance)
              +y3*smooth(8,29,distance) + .12*np.minimum(distance,20))
    upland = mix(upland,mass,smooth(60,79,d)*smooth(.0,2,distance))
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


def relief(x,d,path):
    # Keep the walking grid and the seats fixed. Exposed roots lift the
    # banks beyond the verge, ripples in the sand are only millimetres high.
    r = path[0]
    bay = cove(x,d)
    a = 1.53*x+.77*d+np.sin(.94*d)
    b = 2.71*d-1.28*x+np.sin(.85*x)
    clods = (.058*np.sin(a)*np.sin(b)+.028*np.cos(2.6*a-b)*np.cos(b*2.7)
             +.011*np.cos(8*a+4*b)+.009*np.sin(10.2*x-15*d))
    margin = smooth(1.3,1.88,r)*smooth(1.12,1.36,bay)
    crest = np.sin(20.3*d+2.7*x+1.91*np.sin(a)+1.4*np.sin(.36*x-.77*d))
    ripple = .0032*crest*smooth(1.12,.62,bay)
    return (margin*clods + ripple)*smooth(22.93,24,d)*smooth(62,54,d)*smooth(22,16,abs(x))


def surface(x,d,path):
    return terrain(x,d,path)+relief(x,d,path)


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


def pine_sprays(p, variant):
    # The source supplies two crossed, six-vertex strips along each limb.
    # Fold each around its woody axis and grow smaller, trailing side shoots.
    doc,_ = original("trees")
    def strips(key):
        a = doc["accessors"][p["attributes"][key]]
        return np.frombuffer(source_view("trees",a["bufferView"]),"<f4").reshape(-1,3,2,int(a["type"][-1]))
    pos = strips("POSITION")
    uv = strips("TEXCOORD_0")
    assert np.allclose(uv[:,1,:,0],.5) and np.allclose(uv[:,0,:,0],.002,atol=.001)
    axis = pos.mean(axis=2)
    wing = (pos[:,:,1]-pos[:,:,0])*.5
    randoms = np.random.default_rng(1081+variant)
    def sample(lo,hi):
        return randoms.uniform(lo,hi,(len(axis),1,1))
    # Preserve the trunk attachments and original animation weights.
    centres = [axis]
    widths = [wing]
    if variant < 64:
        for side in (-1,1):
            root = mix(axis[:,0:1],axis[:,1:2],sample(.24,.91))
            direction = (axis[:,2:3]-axis[:,0:1])*sample(.23,.52)
            direction += wing[:,1:2]*side*sample(.63,1.03)
            direction[:,:,1] -= np.linalg.norm(wing[:,1],axis=1)[:,None]*sample(.22,.75)[:,:,0]
            lateral = np.cross(direction,[0,1,0])*sample(.19,.34)
            lateral[:,:,1] = sample(-.12,.12)[:,:,0]*np.linalg.norm(direction,axis=-1)
            centres.append(root+direction*np.array([0,.56,1])[None,:,None])
            widths.append(lateral*np.array([.78,1,.76])[None,:,None])
    n = len(centres)
    mid,wing = np.vstack(centres),np.vstack(widths)
    shape = np.array([-1,0,1])[None,None,:,None]
    verts = mid[:,:,None]+wing[:,:,None]*shape
    sag = np.linalg.norm(wing,axis=2)*randoms.uniform(.28,.65,(len(mid),1))
    verts[:,:,:,1] -= sag[:,:,None]*abs(shape[:,:,:,0])
    def interp(key):
        pair = strips(key)
        grid = np.stack((pair[:,:,0],pair.mean(axis=2),pair[:,:,1]),axis=2)
        return np.tile(grid,(n,1,1,1))
    norm = interp("NORMAL")
    norm += .63*shape*wing[:,:,None]/np.linalg.norm(wing,axis=-1)[:,:,None,None].clip(.01)
    norm /= np.linalg.norm(norm,axis=-1,keepdims=True)
    tint = interp("COLOR_0") * randoms.uniform(.72,1.16,(len(mid),1,1,1))
    tint *= np.array([.69,.94,1.09])[None,:,None,None]
    bend = interp("TEXCOORD_1")
    for i in range(1,n):
        bend[i*len(axis):(i+1)*len(axis),0] = bend[:len(axis),1]
    start = np.arange(len(mid)*9).reshape(-1,3,3)[:,:2,:2].ravel()
    idx = start[:,None]+[0,4,1,0,3,4]
    return primitive(material("trees",p["material"]),idx,POSITION=verts.reshape(-1,3),
                     TEXCOORD_0=interp("TEXCOORD_0").reshape(-1,2),NORMAL=norm.reshape(-1,3),
                     TEXCOORD_1=bend.reshape(-1,2),COLOR_0=tint.reshape(-1,3).clip(0,1))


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
            if name=="trees" and m["name"].startswith("Boughs"):
                prims.append(pine_sprays(p,i))
                continue
            attrs = {k:copy(v) for k,v in p["attributes"].items()}
            if name in ("rocks","understory"):
                y = c.data(attrs["POSITION"])[:,1].copy()
                light = (.32+.68*smooth(-.04,.84*y.max(),y))[:,None]
                tint = light*([.87,.88,.84] if name=="rocks" else [1,.99,.96])
                attrs["COLOR_0"] = put("accessors",dict(bufferView=view(tint.astype("<f4").tobytes()),
                                              type="VEC3",componentType=5126,count=len(y)))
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


def primitive(mat, index, **attrs):
    faces = indices(index)
    attributes = {}
    for key, values in attrs.items():
        a = np.asarray(values, dtype="<f4")
        acc = dict(bufferView=view(a.tobytes()), type="VEC"+str(a.shape[1]),
                   componentType=5126, count=len(a))
        if key == "POSITION":
            acc.update(min=a.min(0).tolist(), max=a.max(0).tolist())
        attributes[key] = put("accessors", acc)
    return dict(attributes=attributes, indices=faces, material=mat)


def mesh(name, mat, index, **attrs):
    return put("meshes", dict(name=name, primitives=[primitive(mat,index,**attrs)]))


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


def sand_material():
    # A periodic height field keeps the grains, mineral flecks and the
    # normals registered. Larger wet and dry patches live on the mesh.
    rand = np.random.default_rng(12873)
    size = 1024
    def noise(n):
        cells = rand.standard_normal((n,n))
        q = np.arange(size)*n/size
        i = q.astype(int)
        j = (i+1)%n
        k = smooth(0,1,q-i)
        rows = mix(cells[:,i],cells[:,j],k)
        return mix(rows[i],rows[j],k[:,None])
    fine, grit, veins = noise(1024),noise(350),noise(17)
    ripple = np.sin(np.arange(size)[:,None]*(tau*9/size)+noise(5)*1.81+veins*.44)
    ridges = ripple*(.57+.39*noise(4))
    fleck = np.maximum(0,grit+.35*fine-1.48)
    value = 14*fine+6*grit-55*fleck+3*ridges+3*veins+4*noise(83)
    rgb = np.array([146,134,115])+value[:,:,None]
    height = .122*fine+.23*grit+.48*fleck+.61*ridges
    def gradient(axis):
        return (np.roll(height,-1,axis)-np.roll(height,1,axis))*.5
    normal = np.stack([-gradient(1),gradient(0),np.ones_like(value)],axis=-1)
    normal /= np.linalg.norm(normal,axis=-1,keepdims=True)
    for name,pixels in [("diff",rgb),("nor_gl",127.5*(1+normal))]:
        filename = f.ROOT/"textures"/f"lake-sand_{name}_1k.jpg"
        Image.fromarray(pixels.clip(0,255).astype("u1")).save(filename,quality=95,subsampling=0)
    return textured("Sand","lake-sand")


def occlusion(xs,ds):
    # Bake soft contact into the soil at each planted instance. Restrict
    # the stamp to its footprint rather than testing the entire grid.
    shade = np.ones((len(ds),len(xs)))
    sizes = {"Pine":(.8,.62),"Sapling":(.52,.46),"rock":(1.16,.83),
             "shrub":(.51,.39),"fern":(.23,.35),"Sweet":(.19,.27),"Woodrush":(.19,.27)}
    for node in f.doc["nodes"]:
        prefix = node["name"].split()[0].split("_")[0]
        if prefix not in sizes or "translation" not in node:
            continue
        x,_,z = node["translation"]
        radius,weight = sizes[prefix]
        radius *= node.get("scale",[1])[0]
        i,j = np.searchsorted(xs,[x-1.6*radius,x+1.6*radius])
        u,v = np.searchsorted(ds,[-z-1.6*radius,-z+1.6*radius])
        dist = ((xs[i:j]-x)**2+(ds[u:v,None]+z)**2)/(radius*radius)
        shade[u:v,i:j] *= 1-weight*np.exp(-1.5*dist)
    return mix(1,shade.clip(.25,1),smooth(0,.82,abs(ds-split))[:,None]).ravel()


def ground(shore, courtyard=False):
    # Spend vertices in the walking corridor. Coarser rings keep the far shore cheap.
    xs = np.r_[np.arange(-72,-20,.9),np.arange(-20,-10,.25),np.linspace(-10,15,301),
               np.arange(15.25,22,.25),np.arange(22,77,.9)]
    ds = np.r_[np.linspace(split,55,187),np.arange(55.25,64,.25),np.arange(64,173,.85)] if shore \
        else np.r_[22.53,22.61,22.69,22.77,np.linspace(22.85,split,201)]
    if shore:
        xs = np.r_[np.arange(-148,-72,2.2),xs,np.arange(78,149,2.2)]
        ds = np.r_[ds,np.arange(174,235,2.2)]
    if courtyard:
        import shore_grade as site
        # Stitch the new slope to the surviving row behind the buildings.
        ds = np.r_[np.linspace(site.DZ-site.rim()[2,0],split,144,endpoint=False),ds]
        xs = np.sort(np.r_[xs,site.rim()[0]-site.DX])
        xs = xs[np.r_[True,np.diff(xs)>.0005]]
    x, d = np.meshgrid(xs, ds)
    path = trail(x, d)
    y = surface(x,d,path)
    if courtyard:
        y = site.grade(x,d,y)
    if shore:
        bake_depth(xs,ds,y)
    dd, dx = np.gradient(y, ds, xs)
    assert (np.diff(xs)>0).all() and (np.diff(ds)>0).all() and np.isfinite(y).all()
    # Both files share the same derivative at the cut.
    lo,hi = split-.08,split+.08
    if not courtyard:
        dd[0 if shore else -1] = (surface(xs,hi,trail(xs,hi))-surface(xs,lo,trail(xs,lo)))/.16
    normal = np.stack([-dx, np.ones_like(y), dd], -1).reshape(-1, 3)
    normal /= np.linalg.norm(normal, axis=1, keepdims=True)
    pos = np.stack([x,y,-d], -1).reshape(-1, 3)
    n = len(xs)
    v = np.arange(y.size).reshape(y.shape)[:-1, :-1].ravel()
    tri = (v[:,None]+[0,1,n+1, 0,n+1,n]).reshape(-1,3)
    # Water is opaque. Keep the shoreline overlap and discard fully submerged faces.
    tri = tri[np.any(y.ravel()[tri] > WATER-.05, axis=1)]
    x, y, d, r = x.ravel(), y.ravel(), d.ravel(), path[0].ravel()
    grain = (.44*np.cos(1.7*x-.6*d)*np.cos(2.2*d+.62*x)
             +.27*np.cos(5.2*x-d*4.8)+.16*np.sin(10.3*x+12.6*d)
             +.13*np.cos(24.2*x-16.7*d))
    dist = bank(x, d)
    bay = cove(x,d)+grain*.087
    cover = smooth(1.046,.826,bay) if shore else np.zeros_like(x)
    if courtyard:
        cover = site.cover(x+site.DX,site.DZ-d+.16*grain,cover)
        bay = 1.4 - .75*cover
        r = np.full_like(r,8.)
    beach = (cover[tri].max(axis=1) > 0. if courtyard
             else cover[tri].min(axis=1) >= 1.)
    # Match the hue of stock forest soil. The floor pales where walkers wore away the moss.
    patches_of_moss = smooth(-.61,.68,np.sin(.89*x+.39*d)+.67*np.sin(d*1.14-.47*x)+grain)
    green = mix(np.array([.18,.164,.081]),np.array([.122,.284,.091]),patches_of_moss[:,None])
    green *= (.67+.45*grain+.48*np.sin(x*.71+d*.64)**2)[:,None]
    green = mix(np.stack([np.interp(x,row1[0],ch) for ch in rim],1),
                green,smooth(22.86,24.75,d)[:,None])
    road = smooth(1.02,.52,r+grain*.27)*smooth(22.26,22.72,d+.06*grain)
    earth = np.array([.85,.78,.62])*(.95+.19*grain)[:,None]
    moss = mix(green, earth, road[:,None])
    # Exposed points stay green. Dark soil shows through only in sheltered pockets.
    pocket = .52*np.sin(.39*x-.23*d) + .35*np.cos(.17*x+.32*d) + .42*grain
    wet = smooth(1.05+.6*pocket, -.15, dist+.28*grain)
    bank_tint = mix(np.array([.075,.18,.091]), np.array([.145,.122,.058]),
                    smooth(-.12,.85,pocket)[:,None])
    moss = mix(moss, bank_tint, (wet*(.48+.38*smooth(-.6,.68,pocket)))[:,None])
    # Damp sand darkens further into the flat parts of the strand.
    wash = dist + .21*grain + .19*np.cos(.64*x-.23*d)
    dry = .26*smooth(.03,.44,wash)+.36*smooth(.41,.84,wash)+.38*smooth(.8,2.8,wash)
    sand = mix(np.array([.176,.126,.071]), np.array([.84,.724,.512]), dry[:,None])
    sand *= (1+.094*grain+.064*np.cos(.59*x+.9*d)+.045*np.sin(11*wash+grain))[:,None]
    sand *= (1-.42*smooth(1.12,.42,abs(x-pier_x))*smooth(48.18,48.88,d))[:,None]
    moss = mix(moss, earth*.87, smooth(1.13,.97,bay)[:,None])
    if courtyard:
        wx,wz = x+site.DX,site.DZ-d
        # Preserve a little filtered shade beneath the decks even at noon.
        shadow = site.patch(wx,wz,-4.52,4.52,-5.75,-1.92,1.1)
        shadow = np.maximum(shadow,site.patch(wx,wz,-6.68,-4.46,-4.7,1.65,.83))
        shadow = np.maximum(shadow,site.patch(wx,wz,6.43,11.91,-4.98,-.38,1.2))
        moss *= (1.-.53*shadow)[:,None]
        at = site.rim()
        moss = mix(moss,np.stack([np.interp(wx,at[0],ch) for ch in at[3:6]],1),smooth(3.8,site.SEAM,wz)[:,None])
    if shore:
        # Pale, dry hummocks on the knoll and cooler undergrowth behind.
        ledge = np.exp(-((x+26)/20)**2 - ((d-88)/12)**2)
        moss *= 1.-.26*smooth(55,85,d)[:,None]
        moss *= 1.+(ledge * (.6+.24*grain))[:,None]*[1.46,.86,.61]
        moss *= 1.+smooth(106,202,d)[:,None]*[-.34,-.23,.41]
    shade = occlusion(xs,ds)
    shade *= 1-.34*np.exp(-((r-.55)/.114)**2)*smooth(.96,1.05,bay)
    moss *= shade[:,None]
    sand *= shade[:,None]
    warped = np.stack([x+.21*np.sin(.78*d+.38*x)+.07*np.cos(2.1*d-.7*x),
                       d-6+.17*np.cos(.56*x-.61*d)+.068*np.sin(x*1.8+d*.65)],1)
    garden_uv = np.stack([np.interp(x,row1[0],ch) for ch in rim_uv],1)/.39
    garden_uv[:,1] += d-22.675
    uv = mix(garden_uv,warped,smooth(22.85,25,d)[:,None])
    if courtyard:
        back_uv = np.stack([np.interp(wx,at[0],ch) for ch in at[6:]],1)/.39
        back_uv[:,1] += site.SEAM-wz
        uv = mix(uv,back_uv,smooth(3.7,site.SEAM,wz)[:,None])
    def section(name, tris, mat, colour, scale, lift=0):
        patches(name, mat, tris, POSITION=pos+[0,lift,0], NORMAL=normal,
                TEXCOORD_0=uv*scale, COLOR_0=colour.clip(0,1))
    section("Pine hollow", tri[~beach], material("ground",0), moss, .39)
    if shore:
        dry = sand_material()
        if courtyard:
            # One opaque surface keeps lighting and shadows continuous at dusk.
            # Match the linear albedo of the forest texture at the shared edge.
            margin = moss * np.array([.525, .453, .360])
            sand = mix(margin, sand, cover[:,None])
            section("Damp sand", tri[beach], dry, sand, .69)
            return
        section("Damp sand", tri[beach], dry, sand, .69)
        # Interpolate coverage across the irregular shore instead of
        # switching the whole triangle from soil to sand at its centre.
        fringe = (~beach) & (cover[tri].max(axis=1)>0.)
        blend = put("materials", dict(f.doc["materials"][dry], name="Sand margin", alphaMode="BLEND"))
        section("Scattered sand", tri[fringe], blend, np.column_stack([sand,cover]), .69,.002)


def root_flares(roots):
    # Contour the exposed roots to the slope, each turning below the humus.
    local = random.Random(421)
    curves = []
    for x,d,_,_,s,i in roots:
        if abs(x)>15 or d>55 or i in (56,58,60,62):
            continue
        phase = local.uniform(0,tau)
        for j in range(local.randrange(4,8)):
            angle = phase+j*2.4
            length = s*local.uniform(.64,1.48)
            arc = local.uniform(-.48,.48)
            for t in (0,.12,.28,.49,.68,.81,1):
                a = angle+t*arc+.13*sin(t*9+phase)
                rad = s*(.015+.138*(1-t)**2)
                curves.append((x+length*t*cos(a),d+length*t*sin(a),rad,t,a))
    x,d,r,t,a = np.transpose(curves)
    y = surface(x,d,trail(x,d))+r*(1.71*np.exp(-14*t)-.38)-.055*smooth(.76,1,t)
    phi = np.linspace(-2.01,2.01,9)[None,:]
    h = np.cos(phi)*np.ones_like(x[:,None])
    n = np.stack([-np.sin(a[:,None])*np.sin(phi),h,-np.cos(a[:,None])*np.sin(phi)],2)
    pos = np.stack([x,y,-d],1)[:,None]+n*r[:,None,None]
    uv = np.stack([np.broadcast_to(phi,h.shape)*.18,t[:,None]+h*.04],2)
    colour = (.16+.46*h.clip(0,1))[:,:,None]*[.83,.89,.76]
    v = np.arange(h.size).reshape(-1,7,9)[:,:-1,:-1].ravel()
    patches("Buttress roots",textured("Exposed roots","knotted_pine_bark"),v[:,None]+[0,9,10,0,10,1],
            POSITION=pos.reshape(-1,3),NORMAL=n.reshape(-1,3),
            TEXCOORD_0=uv.reshape(-1,2),COLOR_0=colour.reshape(-1,3))


def stand(x,d,b):
    # Four scales. Height of vegetation tracks soil depth and exposure.
    if d < 58 or (abs(x)<14 and d<62):
        return 1,1
    if b>18:
        undulation = .5+.5*sin(.103*x+.130*d+.3*cos(.14*x))
        return .67+.24*undulation,.73+.55*undulation
    old = .50 + .23*sin(.136*x-.12*d) + .21*cos(.104*d+.185*x) + .18*sin(.347*x+.19*d)
    mature = .56 + .30*cos(.085*x+.148*d)+.18*sin(.096*x-.067*d)
    # Rocky point, sheltered inlet and a broken margin of young birches.
    gap = max(np.exp(-((x+15)/14)**2-((d-146)/12)**2),
              np.exp(-((x-29)/13)**2-((d-75)/12)**2),
              np.exp(-((x+33)/13)**2-((d-94)/10)**2))
    t = float(smooth(.6,9,b))
    age = (.39+.28*old+.5*mature) * (.66+.34*t) * (1.-.75*gap)
    density = (.33+.85*old)*(.32+.68*t)*(1.-.98*gap)
    if d>76 and d<97 and x<0 and x>-31:
        return 0,0
    return min(density,1.), age

def occupant(x,d):
    return (sin(49.61*x+83.87*d)*22468.39) % 1

def granite():
    # Long fractured ledges point along the same axis as the spur.
    local = random.Random(3001)
    def height(x,d):
        return float(surface(x,d,trail(x,d)))
    for i in range(120):
        x=local.uniform(-45,-8)
        d=local.uniform(76,99)
        edge=bank(x,d)
        if not (-1.9<edge<2.8): continue
        w=local.uniform(.39,1.84)
        y=max(WATER-.62*w,height(x,d)-.17*w)
        place(template("rocks",local.randrange(4)),x,y,d,local.uniform(1.05,1.53),w*.85,w*.55,w*1.48)
    for x,d,s,i in [(-27,90,.98,12),(-26.1,89,.63,2),(-25,88,.58,60),(-21.7,88.9,.55,18),(-17.7,85,.42,2),(-24,91,.83,18),(-23.3,88.2,.72,56),(-28.5,91,.74,58)]:
        if bank(x,d)<.65: continue
        place(template("trees",i),x,height(x,d)-.39,d,local.uniform(0,tau),1.2*s,s,1.17*s)
    for i in range(128):
        x=local.uniform(-30.,-9.)
        d=local.uniform(79,98)
        if bank(x,d)<.29: continue
        s=local.uniform(.33,1.05)
        place(template("understory",1),x,height(x,d)-.19*s,d,local.uniform(0,tau),s,s*.81,s)

def deciduous_groves():
    # The eaves of four small stands use true branches and close leaf sprays.
    # Aspen has a narrow high crown. Silver birch has drooping outer twigs.
    local = random.Random(3317)
    unif = local.uniform
    def broadleaf(birch, variant):
        p,n,uv,rgb,bend,faces=[],[],[],[],[],[]
        leader=unif(-.102,.102)
        wave=unif(-1.,1.)
        def stem(t):
            return np.array([leader*10*t+.105*sin(6*t)*wave,10*t,.33*wave*t+.18*sin(5*t)])
        def tube(a,b,r,s,tint,sections):
            axis=b-a
            axis=axis/np.linalg.norm(axis)
            tangent=np.cross(axis,[1,0,0])
            tangent/=np.linalg.norm(tangent)
            normal=np.cross(axis,tangent)
            start=len(p)
            for i in range(sections):
                angle=tau*i/sections
                out=cos(angle)*tangent+sin(angle)*normal
                for center,rad in [(a,r),(b,s)]:
                    k=len(p)
                    pt=center+rad*out
                    p.append(pt)
                    n.append(out)
                    uv.append([0.,0.])
                    rgb.append(np.array(tint)*(unif(.69,1.) if rad>.047 and local.random()>.032 else .48))
                    bend.append([.0015*pt[1]**2,0.])
                k=start+i*2
                j=start+(i+1)%sections*2
                faces.extend([k,j,j+1,k,j+1,k+1])
        for i in range(58):
            t=i/58
            r=.139*(1.-t)**.82+.009
            s=.139*(1.-t-1/58)**.82+.009
            tone=([.66,.645,.53] if birch else [.23,.258,.172]) if t>.093 else [.128,.105,.086]
            if birch and i%7==3: tone=[.23,.20,.18]
            tube(stem(t),stem(t+1/58),r,s,tone,8)
        branches=[]
        count=31 if birch else 36
        for i in range(count):
            t=mix(.28 if birch else .39,.97,(i+unif(0.,.9))/count)
            a=i*2.39+unif(-.35,.35)
            side=np.array([cos(a),0,sin(a)])
            broad= (1.-(t-.23)**3*2.03) if birch else np.sqrt(max(.0,1.-((t-.615)/.375)**2))
            length=unif(1.24,2.34)*broad
            up=np.array([0.,min(unif(.65,1.66),(.99-t)*8),0.])
            root=stem(t)
            mid=root+side*length*.46+up*.62
            tip=root+side*length+up
            tube(root,mid,.036*(1.3-t),.018*(1.3-t),[.14,.102,.069],4)
            tube(mid,tip,.018*(1.3-t),.005,[.061,.048,.036],4)
            branches.append((t,a,mid,tip))
        timber=primitive(bark,faces,POSITION=p,NORMAL=n,TEXCOORD_0=uv,COLOR_0=rgb,TEXCOORD_1=bend)
        p,n,uv,rgb,bend,faces=[],[],[],[],[],[]
        for t,a,mid,tip in branches:
            for j in range(19):
                angle=a+unif(-1.61,1.61)
                root=mid+unif(.03,1.09)*(tip-mid)
                reach=unif(.32,1.)*(1 if birch else .91)
                v=np.array([cos(angle)*reach,unif(-1.12,.39) if birch else unif(-.44,.78),sin(angle)*reach])
                across=unif(.14,.41)*np.array([-sin(angle),unif(-.77,.77),cos(angle)])
                tint=unif(.52,1.03)*(.55+.55*t)*np.array([.88,1.,.61] if birch else [.62,.81,.65])
                first=len(p)
                for q in (0.,.5,1.):
                    for sign in (-1,1):
                        lobe=root+v*q+across*sign*(1.-.26*q)
                        lobe[1]+=.22*sin(q*3.14)
                        p.append(lobe)
                        n.append([.51*cos(angle+sign*.71),.86,.51*sin(angle+sign*.71)])
                        rgb.append(tint*(.70+.30*q))
                        uv.append([.69+.16*sign,.66-.64*q])
                        bend.append([.0015*lobe[1]**2+.023*q,.04*q])
                faces.extend(first+j for j in [0,1,2,1,3,2,2,3,4,3,5,4])
        sprays=primitive(leaves,faces,POSITION=p,NORMAL=n,TEXCOORD_0=uv,COLOR_0=rgb,TEXCOORD_1=bend)
        label=('Silver birch ' if birch else 'Aspen ')+str(variant)
        return put("meshes",dict(name=label,primitives=[timber,sprays]))
    bark=put('materials',dict(name="Dark bark",pbrMetallicRoughness=dict(metallicFactor=0,roughnessFactor=.94)))
    leaves=material('trees',original('trees')[0]['meshes'][57]['primitives'][0]['material'])
    canopies=[[broadleaf(kind,i) for i in range(3)] for kind in (False,True)]
    placed=[]
    for cx,cd,rad,amount,kind in [(-31,92,6,9,1),(-40,80,7.3,11,0),(-34,89,6,6,0),
                   (25,74,7.,14,1),(33,75,7.,11,0),(29,84,6,12,1),(-42,132,9.,12,1),
                   (12,55,4.,7,1),(-13,56,4.,9,1),(-7,130,6,10,0),(37,104,10,12,1),(-22,81,4,3,1),(-30,84,5.,5,1),(22,67,6.,5,1)]:
        for i in range(amount*6):
            if amount==0:break
            x,d=cx+unif(-rad,rad),cd+unif(-rad,rad)
            edge=bank(x,d)
            if edge<.97 or edge>9.9 or (d<61 and abs(x-pier_x)<11.6):continue
            if any((u-x)**2+(w-d)**2<2.8 for u,w in placed):continue
            y=float(surface(x,d,trail(x,d)))
            s=unif(.52,1.17)*(.56+.48*smooth(.65,5.,edge))
            if d<60: s*=.78
            width=s*unif(.82,1.23)
            place(local.choice(canopies[kind]),x,y-.40,d,unif(0,tau),width,s,width)
            amount-=1
            placed.append((x,d))
    assert placed

def heath(courtyard=False):
    # Clusters of low Vaccinium-like foliage follow shallow pockets in the rock
    # and columns of light on the wooded side of the final switchback.
    r=random.Random(920)
    sample=r.uniform
    p,n,uv,rgb,bend,faces=[],[],[],[],[],[]
    anchors=[]
    for cx,cd,rad in [(-7,43,4),(-4.8,40.5,2.1),(3,41,4),(12.8,46,2.),(-10,49,2.2),
                     (18.,58.,4.7),(-23,87,7),(-29,89,6),(26,74,7),(-13,56,4.2)]:
        for i in range(12):
            x0,d0=cx+sample(-rad,rad),cd+sample(-rad,rad)
            for _ in range(13):
                anchors.append([x0+sample(-1.35,1.35),d0+sample(-.64,.64)])
    x,d=np.transpose(anchors)
    path=trail(x,d)
    y=surface(x,d,path)
    keep=(y>WATER+.11)&(path[0]>1.45)&(cove(x,d)>1.17)&(d>39.6)
    if courtyard:
        # Leave the paved cookout and its beach entrance clear, including
        # the outermost branches of this batched ground cover.
        import shore_grade as site
        wx,wz = x+site.DX,site.DZ-d
        keep &= (d>45.6) & ~((wx>-23.) & (wx< -11.) & (wz> -18.))
        keep &= site.cover(wx,wz,smooth(1.046,.826,cove(x,d)))<.01
    for x,d,y in zip(x[keep],d[keep],y[keep]):
        dry=d>65 or .31*sin(.82*x)+sin(1.33*d)>.5
        h=sample(.16,.42) if not dry else sample(.1,.26)
        tone=np.array([.74,.94,.46] if not dry else [1.,.88,.41])*sample(.66,1.)
        for _ in range(11):
            a=sample(0,tau)
            length=sample(.11,.29)
            width=sample(.054,.103)
            top=h*sample(.61,1.18)
            k=len(p)
            for q in (0.,.5,1.):
                for sign in (-1,1):
                    p.append([x+length*q*cos(a)-width*sign*sin(a),y-.052+top*q+.09*sin(q*2.7),-d+length*q*sin(a)+width*sign*cos(a)])
                    n.append([.5*cos(a+.5*sign),.866,.5*sin(a+.5*sign)])
                    uv.append([.69+.16*sign,.66-.64*q])
                    rgb.append(tone*(.35+.63*q))
                    bend.append([.03*q,.013*q])
            faces.extend(k+j for j in [0,1,2,1,3,2,2,3,4,3,5,4])
    leaf_material = original('trees')[0]['meshes'][57]['primitives'][0]['material']
    patches('Heath',material('trees',leaf_material),faces,POSITION=p,NORMAL=n,TEXCOORD_0=uv,COLOR_0=rgb,TEXCOORD_1=bend)


def foliage(shore):
    start, end = (split, 170) if shore else (23.25, split)
    def points(x0, x1, d0, d1, step):
        xs, ds = np.meshgrid(np.arange(x0,x1,step), np.arange(d0,d1,step))
        offsets = lambda a: np.array([rnd(.06,.94)*step for _ in range(a.size)])
        x = xs.ravel()+offsets(xs)
        d = ds.ravel()+offsets(ds)
        path = trail(x,d)
        height = surface(x,d,path)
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
        return surface(u,v,trail(u,v)).min(axis=1)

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
        if not far or b < 6.7+2.6*sin(.24*x+.18*d):
            trees.append((x,d,y,size*(.58+.39*smooth(.92,6,b)) if far else size,i))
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
            roots.append((x,d,.25*s,float(surface(x,d,trail(x,d))),s,60))
    # Leafy groups on wet headlands. Stagger spacing and maturity along
    # the shore, with shorter branches toward the water.
    for x,d,y,r,b in points(-26,30,start,min(end,64),1.84):
        grove = sin(.87*x+.41*d)+.67*cos(.6*d-.19*x)
        if r<2.8 or b<.42 or abs(x)>15 and b>9 or grove<rnd(-.32,1.65):
            continue
        if any((u-x)**2+(v-d)**2 < .83**2 for u,v in kept):
            continue
        s = min(rnd(.36,1.15),.32*(r-1.42))
        i = rng.choice([56,58,62])
        roots.append((x,d,.36*s,y,s,i))
    for (x,d,_,y,s,i),low in zip(roots,downhill(roots)):
        base = min(y-.17*s, low-.085*s)
        yaw, height = rnd(0,tau),s*rnd(.81,1.24)
        if i in (0,2,12,48):
            height = max(1.05,height)
        den,age = stand(x,d,bank(x,d))
        if occupant(x,d)<den:
            xz = s*(.33+.67*age)
            place(template("trees",i),x,base,d,yaw,xz,height*age,xz)
    root_flares(roots)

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
            rocks.append((x,d,w*.7,float(surface(x,d,trail(x,d))),w,rnd(0,tau),.91))
        for x,d,y,r,b in points(-37,40,49,82,2.07):
            if -.48<b<2.25 and abs(x-pier_x)>13 and sin(.81*x-.36*d)>rnd(-.32,1.25):
                w = rnd(.47,1.73)
                rocks.append((x,d,w*.59,y,w,rnd(0,tau),rnd(.79,1.61)))
    # Secondary fragments collect around the parent rock. Their long
    # axes follow the same fracture with a small amount of rotation.
    chips = []
    for x,d,_,_,w,yaw,_ in rocks:
        if d>58 or abs(x)>18:
            continue
        for _ in range(rng.randrange(1,4)):
            a = rnd(0,tau)
            s = w*rnd(.12,.42)
            chips.append((x+w*cos(a),d+w*sin(a),s,yaw+rnd(-.32,.32),rnd(.64,1.27)))
    x,d,s,a,q = np.transpose(chips)
    path = trail(x,d)
    for x,d,r,b,y,w,yaw,scale in zip(x,d,path[0],cove(x,d),surface(x,d,path),s,a,q):
        if r>1.31+w and b>1.08 and y>WATER-.29:
            rocks.append((x,d,w*.58,y,w,yaw,scale))
    for (x,d,_,y,width,yaw,scale),low in zip(rocks,downhill(rocks)):
        base = min(y-width*.14,low+.09*width)
        model = rng.choice([0,1,2,3]) if width>.56 and d<58 else 1
        length = width if model==1 else width*.6
        place(template("rocks",model),x,base,d,yaw,width,width*scale,length)
    def room(x,d,r):
        # Allow soft growth on the verge but keep the paving and the
        # whole entrance to the sand free of overhanging branches.
        beach = np.hypot((x-pier_x)/10.75,(d-49.7)/7.65)
        entry = np.hypot(x-np.clip(x,-2.94,pier_x),d-43.47)
        return min(r-.86,7.65*(beach-1.035),entry-2.05)

    for x,d,y,r,b in points(-15,18,start,min(end,55),.71):
        patch = sin(.92*x-1.11*d)+.61*cos(2.6*x+d)
        if 1.27 < r < (13 if shore else 7.25) and b > .07 and patch>rnd(-1.35,1.02):
            s = min(rnd(.81,1.86),room(x,d,r)*1.76)
            model, yaw = rng.choice([2,3,4,4]),rnd(0,tau)
            if s>.41:
                place(template("understory",model),x,y-.036,d,yaw,s,s,s)
    if not shore:
        # Break up the bare cut at the former windthrow, retaining a wide sightline.
        for j,(x,d,s) in enumerate([(-6.07,22.84,1.),(-6.66,23.13,1.16),(-7.59,23.55,1.2),
                                   (-2.77,22.89,1.02),(-2.51,23.91,1.23),(-3.2,24.62,.92),
                                   (-6.79,24.53,.84),(-7.73,25.12,1.26)]):
            y = float(surface(x,d,trail(x,d)))
            away = (0 if x<-4.5 else tau*.5)+(2.19 if j%2 else 0)
            place(template("understory",j%2),x,y-.115,d,away+.24*sin(j),s,s,s)
            place(template("understory",3),x,y-.06,d+.13,j*1.1,1.18,1.3,1.18)
    # Keep the costliest shrubs near the trail and the visible forest margin.
    for x,d,y,r,b in points(-16,20,start,min(end,54),1.37):
        limit = 17 if shore and cove(x,d)<1.91 else 7.2
        if 2.06 < r < limit and b > .45 and rng.random() < (.65 if shore else .53):
            s = min(r-1.36,rnd(.74,1.41),room(x,d,r)*.82)
            model,yaw = rng.choice([0,1]),rnd(0,tau)
            if s>.32:
                place(template("understory",model),x,y-.105*s,d,yaw,s,s,s)


def jetty():
    f.node = "Landing"
    deck = WATER+.30
    bolt = c.mat("Blackened iron","494441",.69,.48)
    iron = c.mat("Weathered iron","785437",.52,.68)
    flax = c.mat("Hemp rope","987d5d",0,.89)
    piles = textured("Piles","pine_bark")
    for x in [pier_x-.6, pier_x+.6]:
        c.box(piles,(x,deck-.145,-52.1),(.145,.177,6.99))
    for i, d in enumerate([49.16,51.25,53.35,55.44]):
        c.box(piles,(pier_x,deck-.31,-d),(1.85,.158,.185))
        for side in [-1,1]:
            x = pier_x+side*.864
            top = deck+rnd(.08,.27) if i in (0,3) else deck-rnd(.03,.12)
            c.tube(piles,(x+rnd(-.07,.07),WATER-1.9,-d),(x,top,-d),.098,.076,n=48)
            c.tube(iron,(x,WATER+.017,-d),(x,WATER+.044,-d),.083,n=48)
            if top > deck:
                c.tube(bolt,(x,top-.053,-d),(x,top-.021,-d),.079,n=48)
                for a in np.arange(6)*tau/6:
                    u,v = cos(a),sin(a)
                    c.tube(iron,(x+u*.077,top-.037,-d+v*.077),
                           (x+u*.082,top-.037,-d+v*.082),.006)
                if top>deck+.135:
                    # Three turns of old line remain around the mooring post.
                    a = np.linspace(0,6*tau,193)[:,None]
                    b = np.linspace(0,tau,13)
                    rad = .0086*(1+.074*np.cos(3*b+21*a))
                    profile = .084+rad*np.cos(b)
                    wrap = np.stack([x+profile*np.cos(a),top-.07-.0031*a+rad*np.sin(b),
                                     -d+profile*np.sin(a)],axis=-1)
                    c.detail.grid(flax,wrap)
    # Keep the grain running along each plank, with different cuts on the end grain.
    board = [c.mat("Silvered oak "+str(i), tone,0,.91,"oak_veneer_01_diff_1k.jpg")
             for i,tone in enumerate(["728ea6","7a91b1","657f97","8099b1"])]
    normal = put("images",dict(uri="../textures/oak_veneer_01_nor_gl_1k.jpg"))
    grain = put("textures",dict(source=normal))
    for m in board:
        f.doc["materials"][m].update(normalTexture=dict(index=grain,scale=2.8))
    for i in range(35):
        d = 48.70+.2*i
        w = rnd(1.50,1.596)
        h = deck+rnd(-.005,.005)
        y = rnd(-.003,.003)
        m = rng.choice(board)
        off = rnd(0,1)
        k = len(f.texcoords[f.node,m])
        c.box(m,(pier_x+rnd(-.011,.011),h-.028,-d),(w,.056,rnd(.178,.19)),y,radius=rnd(.003,.007))
        uv = f.texcoords[f.node,m]
        uv[k:] = [(u*.92+off,v*.56+off) for u,v in uv[k:]]
        for x in [pier_x-.6,pier_x+.6]:
            c.tube(iron,(x,h-.004,-d),(x,h+.001,-d),.015)
            c.tube(bolt,(x,h,-d),(x,h+.004,-d),.011,.009)
            c.box(iron,(x,h+.004,-d),(.014,.0008,.0018),rnd(-1.5,1.5))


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


def shingle(shore, courtyard=False):
    # Small worn stepping stones shallowly buried along a run of loose gravel.
    t = np.linspace(20.4,48,900)
    x = np.interp(t,route[:,1],route[:,0])
    length = np.r_[0,np.cumsum(np.hypot(np.diff(x),np.diff(t)))]
    stones = []
    for _ in range(1480):
        a,b = rng.choice([-1,1])*rnd(.18,.92),rnd(3.1,length[-1]-3.6)
        i = np.searchsorted(length,b)
        angle = np.arctan2(x[i]-x[i-1], t[i]-t[i-1])
        radius = rnd(.015,.061) if abs(a)>.65 else rnd(.008,.025)
        stones.append((x[i]+a*cos(angle), t[i]-a*sin(angle), radius))
    # Leave open sand between strings of pebbles along the high-water mark.
    if shore:
        for centre, count in [(-8.,31),(-4.2,12),(-2.2,29),(.8,17),(5.4,33),(9.7,18),(12.4,36)]:
            for _ in range(count*4):
                x1 = centre+rng.triangular(-1.82,1.82)
                d = strand(x1)+rng.triangular(-1.45,.21,-.19)
                stones.append((x1,d,.006+.088*rng.random()**3.8))
        stones.extend((x,d,r) for x,d,r,kind in waterline() if kind=="rock")
    pts,indices,colour,normal = [],[],[],[]
    for x,d,radius in stones:
        if (d>=split) != shore or (courtyard and d<46.7):
            continue
        off,angle = len(pts),rnd(0,tau)
        stone = np.array(rng.choice([[1,.92,.78],[.72,.86,1],[1,.74,.57]]))*rnd(.24,.86)
        if d>46.5:
            stone *= .55
        # Larger, weathered stones at the far waterline have a dark wet
        # skirt and an uneven crown instead of the flat tops of the gravel.
        boulder = radius>.2
        if boulder:
            stone *= np.array([.22,.25,.24])
        colour.append(stone)
        normal.append([0,1,0])
        h = radius*(rnd(.37,.84) if boulder else rnd(.28,.65))
        pts.append([x,d,h])
        sides = 12 if boulder or radius>.04 else 7
        width = rnd(.51,.96)
        for ring,(reach,lift,up) in enumerate([(.53,.87,.88),(.93,.39,.45),(1,-1.23,.07)]):
            for i in range(sides):
                a = tau*i/sides
                r = radius*reach*rnd(.9,1.08)
                u,v = cos(a),sin(a)
                dx,dv = u*cos(angle)-v*width*sin(angle),u*sin(angle)+v*width*cos(angle)
                colour.append(stone*(1-ring*.32))
                normal.append([cos(a+angle)*(1-up**2)**.5,up,-sin(a+angle)*(1-up**2)**.5])
                pts.append([x+r*dx,d+r*dv,h*lift*rnd(.76,1.11)])
                j,k = off+1+ring*sides+i,off+1+ring*sides+(i+1)%sides
                if not ring:
                    indices.extend([off,j,k])
                if ring<2:
                    indices.extend([j,j+sides,k+sides,j,k+sides,k])
    x,d,h = np.transpose(pts)
    y = surface(x,d,trail(x,d))+h
    patches("Patches of gravel",material("paths",0),indices,
            POSITION=np.stack([x,y,-d],1), NORMAL=normal,
            TEXCOORD_0=np.stack([x,d],1)*1.6, COLOR_0=colour)


def tuft(name, tall, cool=False):
    # A clump shares one transform across several fans of wind-bent blades.
    pts,idx,uv,bend,normals,colours = [],[],[],[],[],[]
    fans = [(-.22,.04,.74),(.19,.12,.87),(0.,-.13,1.)] if tall else [(-.10,0.,1.),(.11,.06,.75)]
    for i in range(len(fans)*(40 if tall else 34)):
        cx,cz,size = fans[i%len(fans)]
        a = rnd(0,tau)
        b = rnd(0,tau)
        rad = rnd(0,.17)
        height = size*(rnd(.42,1.03) if tall else rnd(.065,.245))
        width = rnd(.007,.017) if tall else rnd(.0023,.0057)
        lean = height*rnd(.15,.96)
        sun = [[.115,.212,.031],[.18,.19,.033],[.058,.159,.024],[.27,.20,.052]]
        shade = [[.027,.091,.009],[.038,.117,.037],[.033,.068,.017],[.075,.125,.027]]
        tint = np.array(rng.choice(shade if cool else sun))
        if cool:
            height *= .71
        if tall:
            tint *= [.72,.88,.92]
        start = len(pts)
        for t,side in [(0,-1),(0,1),(.36,-1),(.36,1),(.74,-1),(.74,1),(1,0)]:
            w = side*width*(1-.64*t)
            x = cx+rad*cos(b)+cos(a)*lean*t*t
            z = cz+rad*sin(b)+sin(a)*lean*t*t
            pts.append([x-w*sin(a),height*t-.125*(1-t)**3-lean*t**4*.53,z+w*cos(a)])
            uv.append([.5+side*.5,1-t])
            bend.append([t*height*.11,t*height*.07])
            colours.append(tint*(.13+.92*t))
            tilt = 1.15-.91*t
            normals.append([-sin(tilt)*cos(a),cos(tilt),-sin(tilt)*sin(a)])
        idx.extend(start+i for i in [0,1,3,3,2,0,2,3,5,5,4,2,4,5,6])
    return mesh(name,material("understory",4),idx,POSITION=pts,NORMAL=normals,
                TEXCOORD_0=uv,TEXCOORD_1=bend,COLOR_0=colours)


def grasses(shore):
    rng.seed(7330+shore)
    grass = tuft("Sweet grass",False)
    dark = tuft("Woodrush",False,True)
    # Along the trail, at the edge of the sand and close to the gently shelving water.
    start, end = (split, 52) if shore else (23.31, split)
    for count, bank_side in [(310 if shore else 860,False),(360 if shore else 0,True)]:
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
        h = surface(x,d,path)
        for x,d,y,r,b in zip(x,d,h,path[0],cove(x,d)):
            if r>.79 and y>WATER-.06 and b>1.046 and np.hypot((x-pier_x)/10.75,(d-49.7)/7.65)>1.034:
                s = min(rnd(.61,1.64), (r-.55)*2.1)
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
    y = surface(x,d,trail(x,d))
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
    for i,(shape,depth) in enumerate([(.85,.96),(.27,.44),(.65,.94),(.85,.85)]):
        x0 = i*256+128
        draw.polygon([(x0-4,637),(x0,11),(x0+4,637)],(44,37,32))
        draw.polygon([(x0-3,637),(x0,215),(x0+1,637)],(67,55,43))
        # Leave windows through the crowns and vary the projection of
        # individual whorls. Gaps near the leader survive against the sky.
        for j in reversed(range(53)):
            t = (j+rnd(-.19,.87))/53
            y0 = (t*depth+.023)*640
            width = (max(0,t)**shape*107+4)*rnd(.57,1.07)
            for side in (-1,1):
                reach = side*width*rnd(.39,.97)
                droop = width*rnd(.11,.73)
                shade = rnd(.41,.96)*(1.17-.51*t)
                for k in range(38):
                    a = k/38
                    x = x0+reach*a
                    y = y0+droop*(1.93*a-1.11*a*a)
                    length = (width*.23+3.1)*(1-.68*a)
                    light = shade*rnd(.68,1.27)
                    tip = (x+side*length*rnd(.28,1.),y+length*rnd(-.47,1.15))
                    col = (int(71*light),int(96*light),int(70*light))
                    draw.line([(x,y),tip],col,width=int(.26*length)+1)
                    for step in [.25,.5,.75,.93]:
                        px,py = mix(x,tip[0],step),mix(y,tip[1],step)
                        draw.line([(px,py),(px+side*length*.23,py-length*rnd(.11,.38))],
                                  col,width=int(length*.09)+1)
    for i in (4,5):
        x0 = i*256+128
        draw.polygon([(x0-4,637),(x0,37),(x0+4,637)],(181,182,168) if i==4 else (98,101,83))
        draw.polygon([(x0-3,637),(x0,104),(x0,637)],(136,135,118))
        bark = random.Random(945+i)
        for _ in range(52):
            y = int(bark.triangular(318,632,632))
            x = x0+bark.randint(-3,2)
            draw.line([(x,y),(x+bark.randint(0,2),y-bark.randint(1,6))],(49,45,38),width=2)
        # Branches rise outwards, then trail down in loose groups of leaves.
        for j in reversed(range(37)):
            t = (j+rnd(-.5,.5))/37
            y0 = 96+t*(408 if i==4 else 294)
            reach = (-1)**j*(19+(74*sin(t*2.7) if i==4 else 82*sin(.31+2.67*t)**.54))*rnd(.17 if j%5==1 else .32,1.01)
            rise = min(y0-36,rnd(72,137))
            draw.line([(x0,y0),(x0+.66*reach,y0-.42*rise),(x0+reach,y0-rise)],(84,79,64),width=2)
            for _ in range(15):
                a = rnd(.14,1.)
                x = x0+reach*a+rnd(-14,14)
                y = y0-rise*a*a+rnd(-12,23)
                light = (.95-.39*t)*rnd(.58,1.22)
                for _ in range(23):
                    u,v = x+rnd(-9,9),y+rnd(-14,21)
                    if v<5 or abs(u-x0)>117:
                        continue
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


def ridge(courtyard=False):
    rng.seed(4657)
    mat = ridge_atlas()
    rng.seed(4658)
    x,d = np.meshgrid(np.arange(-71,74,1.63), np.arange(22.9,170,1.63))
    x,d = x.ravel(),d.ravel()
    bx,bd = np.meshgrid(np.arange(-137,140,2.72),np.arange(64,219,2.72))
    inland = bank(bx,bd)
    second = (inland>18.) & (inland<78.) & ((bd>85)|(abs(bx)<99))
    x,d = np.r_[x,bx[second]],np.r_[d,bd[second]]
    x = x.ravel()+[rnd(0,1.63) for _ in range(x.size)]
    d = d.ravel()+[rnd(0,1.63) for _ in range(d.size)]
    inland = bank(x,d)
    dist = np.hypot(x-pier_x,d-53)
    keep = ((d>=48)&(dist>16)&(inland>1.15)&(inland<77.)) | ((d<48)&(abs(x)>16)&(abs(x)<32))
    if courtyard:
        keep &= (d>=48) | ((d>26.) & (abs(x-2.65)>25))
    x,d,dist = x[keep],d[keep],dist[keep]
    h = surface(x,d,trail(x,d))
    if courtyard:
        import shore_grade as site
        h = site.grade(x,d,h)
    idx,pos,norm,uv,colors,bend = [],[],[],[],[],[]
    for x,d,r,y,b in zip(x,d,dist,h,inland[keep]):
        den,age = stand(x,d,b)
        if occupant(x,d)>=den:
            continue
        a = (x-pier_x)/r
        c = (d-53)/r
        if d<48:
            # Seen side-on from the trail rather than across the water.
            a,c = np.sign(x),0.
        # Mature trees share a skyline with their neighbours. Birch groves follow
        # sheltered low banks, with a cooler layer of conifers behind them.
        grove = sin(.22*x+.12*d)+.74*sin(.32*d-.13*x)+.38*cos(.71*x+.53*d)
        soil = .5+.5*sin(.184*x-.085*d+.32*cos(.31*x))
        moist = smooth(10.,1.7,b)
        pioneer = np.exp(-((x-28)/15)**2 - ((d-78)/19)**2)
        deciduous = d>51 and b<24 and grove+.66*moist+1.7*pioneer>rnd(.78,1.64)
        aspen = deciduous and soil>.64 and b>2.9
        spruce = not deciduous and (soil-.53*moist+rnd(-.20,.20)>.21 or b>26)
        top = (13.1+3.27*sin(.113*x+.086*d)+2.3*sin(.082*d-.22*x)
               +1.31*sin(.47*x-.35*d))*(1-.2*smooth(50,102,r))
        height = top*rnd(.56,1.25)*(.4+.61*smooth(1.15,9,b))
        height *= age
        if deciduous:
            height *= .88
        width = height*(rnd(.245,.39) if deciduous else rnd(.174,.295))
        shade = np.array([.94+.08*grove,1.,.98-.09*grove])*rnd(.62,1.27)
        u = (5 if aspen else 4) if deciduous else (rng.choice([0,2,3]) if spruce else 1)
        if spruce:
            shade *= [.64,.78,.85]
            width *= .91
        elif aspen:
            shade *= [.82,1.,1.18]
            width *= .86
        elif deciduous:
            shade *= [1.25,1.16,.83]
        else:
            width *= 1.10
            shade *= [.91,.98,1.02]
        if d>109:
            # Leave a shallow valley between the headlands, visible from the path.
            valley=np.exp(-((x+15.)/22.)**2-((d-152)/24.)**2)
            height *= (1.-.62*valley)
            width *= (1.-.48*valley)
        if b>16:
            height *= .77+.22*sin(.06*x-.17*d)
            shade *= .78
        if b>18:
            width *= 1.05
            shade *= [.85,.95,1.07]
        lean = height*rnd(-.059,.059)
        # Replace the front rank with branched trees on the headlands.
        if (d>=48 and b<4.8 and r<43) or (d<48 and abs(x)<19):
            continue
        if d>=48 and ((r<27 and b<11) or (b<10 and rng.random()<.09)):
            model = rng.choice([56,58]) if deciduous else rng.choice([64,66,68,72,76,80])
            sy = height/(4.7 if deciduous else 12.1)
            sx = width/(2.4 if deciduous else 2.95)
            place(template("trees",model),x,y-.39,d,rnd(0,tau),sx,sy,sx)
            continue
        # Bow the distant crowns toward the lake. Normals wrap around
        # their perimeter so the two flanks respond to the sun separately.
        k = len(pos)
        for row,t in enumerate([0,.31,.68,1]):
            for col,side in enumerate([-1,0,1]):
                dx = width*side+lean*t
                bulge = width*(.33-.58*abs(side))*sin(t*3.14)
                pos.append((x+c*dx-a*bulge,y-.78+(height+.21)*t,-d+a*dx+c*bulge))
                nx,nz = -.31*a+.55*c*side,.31*c+.55*a*side
                norm.append((nx,(1-nx**2-nz**2)**.5,nz))
                uv.append(((u+.50+side*.49)/8, .997-.994*t))
                colors.append(np.clip(shade*(.31+.79*t)*(.97-.13*abs(side)),0,1))
                bend.append((.19*t*t,.022*t))
                if row and col:
                    j = k+3*row+col
                    idx.extend([j-4,j-3,j,j-4,j,j-1])
    # Bury the base of each fan. Cropping the birch crowns gives low
    # rounded shrubs without another texture or draw call.
    x,d,size,kind = zip(*(p for p in waterline() if p[3]!="rock"))
    x,d = np.array(x),np.array(d)
    for x,d,s,kind,y in zip(x,d,size,kind,surface(x,d,trail(x,d))):
        shrub = kind=="shrub"
        if np.hypot(x-pier_x,d-53)<34:
            if shrub:
                place(template("trees",56),x,y-.16,d,rnd(0,tau),.46*s,.32*s,.46*s)
            else:
                place(template("understory",3),x,y-.045,d,rnd(0,tau),1.7*s,2.1*s,1.7*s)
            continue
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
            colors.append(np.clip(shade*(.33+.67*t),0,1))
            bend.append((0.,0.))
    patches("Spruce ridge",mat,idx,POSITION=pos,NORMAL=norm,
            COLOR_0=colors,TEXCOORD_0=uv,TEXCOORD_1=bend)


def bake(shore):
    rng.seed(4655+shore)
    c.begin()
    for cache in [texture, material, template]:
        cache.cache_clear()
    foliage(shore)
    if shore:
        granite()
        deciduous_groves()
        heath()
        jetty()
        reeds()
    paving(shore)
    shingle(shore)
    grasses(shore)
    ground(shore)
    if shore:
        ridge()
    # Bevy indexes named meshes by their glTF label.
    assert len({m["name"] for m in f.doc["meshes"]}) == len(f.doc["meshes"])
    name = "nature/lake-"+("shore" if shore else "trail")
    f.save(name)
    triangles = sum(f.doc["accessors"][p["indices"]]["count"]//3 for node in f.doc["nodes"]
                    for p in f.doc["meshes"][node["mesh"]]["primitives"])
    print(name,len(f.blob),"bytes,",len(f.doc["nodes"]),"nodes,",triangles,"triangles")


if __name__ == "__main__":
    bake_grid()
    bake(False)
    bake(True)
