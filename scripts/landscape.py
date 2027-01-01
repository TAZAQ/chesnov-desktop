"""Bake World 2 from the survey. Usage: python scripts/landscape.py [Chesnov-World-2/data].

The three plant libraries store reusable local meshes. The survey in flora.csv is supplemented
by ferns beneath the deck and dog roses along the beach. Run with NumPy and Pillow. No source map is loaded by the game.
"""
import csv
import math
import random
import shutil
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

import cottage as c
from cottage import f

ASSETS = c.root.parent
WATER = -5.40
PIER_X, PIER_Z = -2.50, -17.23
RNG = random.Random(12020)
rand = RNG.uniform

# Crown centres and radii in metres. The bank narrows to a shallow shelf
# between the two rocks. Keep the low trailing plants above the waterline.
ROSEHIPS = (
    (10.51,-14.06,.61), (9.74,-14.61,.74), (11.28,-14.63,.69),
    (10.48,-14.97,.83), (9.95,-15.62,.76), (11.31,-15.49,.72),
    (10.83,-16.09,.86), (9.87,-16.49,.76), (11.32,-16.94,.72),
    (10.27,-17.02,.92), (10.53,-17.81,.70), (9.81,-17.74,.57),
    (9.70,-18.35,.72), (9.18,-18.41,.49), (8.65,-18.77,.49),
    (8.65,-19.33,.45),
)


def smooth(a, b, x):
    t = np.clip((x-a)/(b-a), 0, 1)
    return t*t*(3-2*t)


def sample(grid, x, z, key="height_m"):
    # The basin's Z runs downhill, while the detailed site starts in the water.
    def bracket(axis, p):
        s = 1 if axis[0] < axis[-1] else -1
        q = np.interp(s*p, s*axis, np.arange(len(axis)))
        i = np.minimum(q.astype(int), len(axis)-2)
        return i, q-i
    i, u = bracket(grid["x"], x)
    j, v = bracket(grid["z"], z)
    a = grid[key]
    return (a[j,i]*(1-u) + a[j,i+1]*u)*(1-v) + (a[j+1,i]*(1-u) + a[j+1,i+1]*u)*v


def rear(x, z, plants):
    # The survey ends behind the house. Fit the continuation to nearby roots
    # before blending it into the wooded hills beyond the measured area.
    roots = [(p[0],p[2],p[1]+(.12 if kind in ("aspen","birch","pine") else .04))
             for kind, _, _, p, _, _ in plants if p[2] > 4.]
    a, b, h = np.array(roots).T
    result = np.empty_like(x)
    for start in range(0,len(x),512):
        sl = slice(start,start+512)
        r2 = (x[sl,None]-a)**2 + (z[sl,None]-b)**2
        w = (.035 + r2)**-1.6
        result[sl] = (w*h).sum(1)/w.sum(1)
    return result + smooth(33,63,z)*(4+2*np.sin(x*.17+z*.13))


def terrain(site, basin, plants):
    # One lattice for all patches. Compute derivatives before partitioning so
    # coincident edges share the same heights, normals and texture coordinates.
    xs = np.r_[np.arange(-153,-60,2.2), np.arange(-60,-30,.6), np.arange(-30,-21,.25),
               site["x"], np.arange(14.35,27,.25), np.arange(27.5,60,.6), np.arange(61,144,2.2)]
    zs = np.r_[np.arange(-202,-132,2.2), np.arange(-132,-90,.8), np.arange(-90,-32,1.3),
               np.arange(-32,-26.4,.42), site["z"], np.arange(13.95,21,.25), np.arange(21.3,64,1.)]
    x, z = np.meshgrid(xs,zs)
    h = sample(basin,x,z)
    back = (z > basin["z"][0])
    h[back] += (rear(x[back],z[back],plants)-h[back])*smooth(5.4,8,z[back])
    edge = np.minimum.reduce([x+20.9,14.1-x,z+26.3,13.7-z])
    h += (sample(site,x,z)-h)*smooth(0,.6,edge)
    dz, dx = np.gradient(h,zs,xs)
    normal = np.stack([-dx,np.ones_like(h),-dz],axis=2)
    normal /= np.linalg.norm(normal,axis=2,keepdims=True)
    mask = sample(site,x,z,"sand") * smooth(0,.5,edge)
    land = dict(x=xs,z=zs,height_m=h,sand=mask)
    assert np.isfinite(h).all() and np.isfinite(normal).all()
    assert abs(sample(land,PIER_X,-18.50)-WATER) < .005
    assert abs(sample(land,-10.75,-9.65)+4.08) < .002
    return land, normal


def begin():
    c.begin()
    f.doc["asset"]["generator"] = "Chesnov landscape"
    f.doc["samplers"] = [dict(wrapS=10497,wrapT=10497,magFilter=9729,minFilter=9987)]


def put(key, value):
    items = f.doc.setdefault(key,[])
    items.append(value)
    return len(items)-1


def texture(name):
    uri = "../textures/"+name
    assert (c.root/"textures"/name).is_file(), name
    for i, t in enumerate(f.doc.get("textures",[])):
        if f.doc["images"][t["source"]]["uri"] == uri:
            return dict(index=i)
    source = put("images",dict(uri=uri))
    return dict(index=put("textures",dict(source=source,sampler=0)))


def material(name, diffuse=None, normal=None, mask=False, colour=(1,1,1)):
    i = f.material(name,colour,0,.91)
    m = f.doc["materials"][i]
    m["doubleSided"] = mask
    if diffuse:
        m["pbrMetallicRoughness"]["baseColorTexture"] = texture(diffuse)
    if normal:
        m["normalTexture"] = dict(**texture(normal),scale=.74)
    if mask:
        m.update(alphaMode="MASK",alphaCutoff=.41)
    return i


def array(values, attr):
    a = np.ascontiguousarray(values,dtype="<f4" if attr else
                             ("<u2" if np.max(values)<65535 else "<u4"))
    assert np.isfinite(a).all() and a.size
    view = put("bufferViews",dict(buffer=0,byteOffset=len(f.blob),byteLength=a.nbytes))
    f.blob.extend(f.pad(a.tobytes()))
    acc = dict(bufferView=view,count=len(a) if attr else a.size,
               type=f"VEC{a.shape[1]}" if attr else "SCALAR",
               componentType=5126 if attr else 5123 if a.itemsize == 2 else 5125)
    if attr == "POSITION":
        acc.update(min=a.min(0).tolist(),max=a.max(0).tolist())
    return put("accessors",acc)


def surface(mat, indices, **attrs):
    n = len(attrs["POSITION"])
    assert np.max(indices)<n and np.min(indices)>=0
    assert all(len(v)==n for v in attrs.values())
    return dict(material=mat,indices=array(indices,None),
                attributes={k:array(v,k) for k,v in attrs.items()})


def mesh(name, *prims):
    return put("meshes",dict(name=name,primitives=list(prims)))


def place(index, name, at=None, rotation=None, scale=None):
    node = dict(mesh=index,name=name)
    if at is not None:
        node.update(translation=at, rotation=rotation, scale=scale)
    f.doc["scenes"][0]["nodes"].append(put("nodes",node))


def save(stem):
    f.save("nature/"+stem)
    total = sum(f.doc["accessors"][p["indices"]]["count"]//3
                for n in f.doc["nodes"] for p in f.doc["meshes"][n["mesh"]]["primitives"])
    print(f"{stem}: {len(f.doc['nodes'])} nodes, {total:,} triangles")


def patches(name, mat, faces, **attrs):
    # Group by tile, never by individual leaf, blade or sand triangle.
    faces = np.asarray(faces).reshape(-1,3)
    p = attrs["POSITION"][faces[:,0]]
    keys = np.searchsorted([-55,-27,-12,-2,10,26,55],p[:,0]) + 8*np.searchsorted(
        [-132,-93,-50,-25,-14,-7,4,15],p[:,2])
    for key in np.unique(keys):
        used, order = np.unique(faces[keys==key], return_inverse=True)
        chunk = surface(mat,order,**{k:v[used] for k,v in attrs.items()})
        label = f"{name} {key}"
        place(mesh(label,chunk),label)


def sand_grains():
    # Only the millimetre-scale detail repeats. Periodic Gaussian filtering
    # keeps the texture seamless and rolls off subpixel noise before export.
    rng = np.random.default_rng(2461)
    size = 1024
    freq = np.fft.fftfreq(size)[:,None]**2 + np.fft.rfftfreq(size)**2

    def grains(radius):
        source = rng.standard_normal((size,size))
        blur = np.exp(-2*math.pi**2*radius**2*freq)
        layer = np.fft.irfft2(np.fft.rfft2(source)*blur)
        return layer/layer.std()

    fine, grit, coarse, dust = (grains(r) for r in (.48,1.15,2.65,7.6))
    quartz = smooth(2.,3.,coarse+.11*grit)
    mica = smooth(1.58,2.62,-grit+.13*dust)
    tone = 8.6*fine+6.1*grit+3.7*coarse+4.2*dust+22*quartz-23*mica
    warm = 3.8*grit-2.7*fine-6*quartz
    rgb = np.stack([149+tone+warm,135+tone,113+tone-warm],axis=2)

    # Derive relief from the same grains, including tiny rounded inclusions.
    relief = .049*fine+.105*grit+.14*coarse+.57*quartz-.04*mica
    dx,dv = ((np.roll(relief,1,a)-np.roll(relief,-1,a))*.5 for a in (1,0))
    normal = np.stack([dx,dv,np.ones_like(dx)],axis=2)
    normal /= np.linalg.norm(normal,axis=2,keepdims=True)
    for name,pixels in [("shore-sand",rgb),("shore-sand-normal",127.5*(1+normal))]:
        image = Image.fromarray(np.clip(np.rint(pixels),0,255).astype(np.uint8))
        image.save(c.root/"textures"/(name+".jpg"),quality=95,subsampling=0)


def strand(x, z, h):
    # Give the whole beach one continuous colour field. Coarse variations in
    # dampness and deposits remain visible as the fine texture recedes.
    rng = np.random.default_rng(2187)

    def field(u,v):
        i,j = np.floor(u).astype(int),np.floor(v).astype(int)
        a,b = smooth(0,1,u-i),smooth(0,1,v-j)
        i,j = i-i.min(),j-j.min()
        g = rng.uniform(-1,1,(j.max()+2,i.max()+2))
        return (g[j,i]*(1-a)+g[j,i+1]*a)*(1-b)+(g[j+1,i]*(1-a)+g[j+1,i+1]*a)*b

    u = x+.22*field(.42*x,.39*z)+.031*field(1.53*x,1.42*z)
    v = z+.23*field(.37*x,.41*z)+.027*field(1.24*x,1.65*z)
    uv = np.column_stack([.93*u+.37*v,.37*u-.93*v])*.67
    bank = field(.27*u-.14*v,.17*u+.38*v)
    wash = field(.63*u,1.41*v+.51*bank)
    drift = field(1.38*u+.62*v,3.38*v-.53*u+.37*wash)
    dry = smooth(WATER+.01,WATER+.48,h+.027*bank+.021*wash+.012*drift)
    tint = np.array([.234,.163,.087])+dry[:,None]*[.59,.55,.44]
    tint *= (1+.126*bank+.108*wash+.081*drift)[:,None]
    return uv,np.minimum(tint,1.)


def soil(land, normals, shore):
    x,z = np.meshgrid(land["x"],land["z"])
    n = x.shape[1]
    h = land["height_m"]
    i = np.arange(h.size).reshape(h.shape)[:-1,:-1].ravel()
    i = i[(z.ravel()[i]<-7)==shore]
    faces = (i[:,None]+[0,n,n+1, 0,n+1,1]).reshape(-1,3)
    x,z,h = x.ravel(),z.ravel(),h.ravel()
    # Keep the actual sand and its lighting beneath translucent water. The
    # fragment shader reaches full opacity after 55 cm of travel underwater.
    # Preserve the whole bed under the piles even beyond that depth.
    pier = (abs(x-PIER_X)<=3.3) & (z>=PIER_Z-9.5) & (z<=PIER_Z)
    shoal = (abs(x-PIER_X)<17.) & (z>-25.) & (h>WATER-.68)
    faces = faces[((h>WATER-.12)|pier|shoal)[faces].any(1)]
    cover = land["sand"].ravel()
    grain = .43*np.sin(2.7*x-.82*z)*np.cos(1.7*z)+.27*np.cos(5.3*x+3.1*z)+.3*np.sin(.39*x+z)
    heather = .5+.27*np.sin(.68*x-.35*z)+.22*np.cos(.16*x+.32*z)
    # Wet earth gives way to moss at different heights on each headland.
    # A uniform wet strip turns into a straight line in the distant view.
    wet = smooth(WATER+.93,WATER-.19,h+.19*grain+.69*(heather-.46))
    moss = np.outer(.74+.29*grain+.5*heather,[.14,.36,.115])
    peat = np.outer(.67+.34*grain+.49*heather,[.17,.20,.091])
    moss += (peat-moss)*wet[:,None]
    # Bright woodland ground cover picks up diffuse light under the deck.
    shade = smooth(8.,4.,abs(x))*smooth(2.,.7,abs(z+5.9))
    moss *= (1+.56*shade)[:,None]
    earth = material("Woodland earth","forest_ground_04_diff_1k.jpg","forest_ground_04_nor_gl_1k.jpg")
    pos = np.stack([x,h,z],1)
    norm = normals.reshape(-1,3)
    uv = np.stack([x,-z],1)
    clean = cover[faces].min(1) > .997
    patches("Forest floor",earth,faces[~clean],POSITION=pos,NORMAL=norm,
            TEXCOORD_0=uv*.41,COLOR_0=moss)
    if shore:
        sand = material("Sand","shore-sand.jpg","shore-sand-normal.jpg")
        # Interpolate fractional cover at the edge instead of selecting the
        # material by triangle centre, which creates a sawtooth along the bank.
        border = (~clean)&(cover[faces].max(1)>.001)
        # At grazing angles the 1.5 mm lift can expose a hairline of dark
        # earth. Overlap one ring of solid sand with identical UVs and tint.
        rim = np.zeros(len(x),dtype=bool)
        rim[faces[border]] = True
        border |= clean & rim[faces].any(1)
        used = np.unique(faces[clean | border])
        tint = np.empty_like(pos)
        uv[used],tint[used] = strand(x[used],z[used],h[used])
        patches("Strand",sand,faces[clean],POSITION=pos,NORMAL=norm,TEXCOORD_0=uv,COLOR_0=tint)
        fringe = put("materials",dict(f.doc["materials"][sand],name="Sand fringe",alphaMode="BLEND"))
        patches("Strand edge",fringe,faces[border],POSITION=pos+[0,.0015,0],NORMAL=norm,
                TEXCOORD_0=uv,COLOR_0=np.column_stack([tint,cover]))

def plants_from(path):
    def fields(row,names):
        return [float(row[k]) for k in names.split()]
    with path.open(encoding="utf-8-sig",newline="") as file:
        rows = [(r["kind"],r["model"].split("/")[-1],r["node"],fields(r,"x y z"),
                 fields(r,"qx qy qz qw"),fields(r,"sx sy sz")) for r in csv.DictReader(file)]
    assert len(rows)==3330
    return rows


def library(stem):
    # Read individual local-space species, never the source scene's placements.
    # This also lets a regenerated GLB serve as the next run's mesh library.
    doc, blob = f.read("nature/"+stem)
    def data(i):
        a = doc["accessors"][i]
        v = doc["bufferViews"][a["bufferView"]]
        dtype = {5123:"<u2",5125:"<u4",5126:"<f4"}[a["componentType"]]
        size = 1 if a["type"]=="SCALAR" else int(a["type"][-1])
        return np.frombuffer(blob,dtype,a["count"]*size,
                             v["byteOffset"]+a.get("byteOffset",0)).reshape(-1,size)
    def image(ref):
        if not ref:
            return None
        img = doc["images"][doc["textures"][ref["index"]]["source"]]
        return Path(img["uri"]).name if "uri" in img else "lake-"+img["name"]
    def part(p):
        m = doc["materials"][p["material"]]
        pbr = m["pbrMetallicRoughness"]
        params = (m["name"], image(pbr.get("baseColorTexture")),image(m.get("normalTexture")),
                  m.get("alphaMode")=="MASK",tuple(pbr["baseColorFactor"][:3]))
        return params, data(p["indices"]), {k:data(i) for k,i in p["attributes"].items()}
    meshes = {m["name"]:[part(p) for p in m["primitives"]] for m in doc["meshes"]}
    return meshes


def white_bark():
    # A repeatable, tileable bark texture with lenticels and dark scars.
    randoms = random.Random(392)
    bark = Image.new("RGB",(512,512),(216,214,199))
    draw = ImageDraw.Draw(bark)
    for i in range(2600):
        x,y = randoms.randrange(512),randoms.randrange(512)
        length = int(1+randoms.expovariate(.071))
        shade = randoms.randrange(42,126) if i%11==0 else randoms.randrange(153,243)
        for offset in [0,-512]:
            draw.line((x+offset,y,x+offset+length,y),
                      (shade,shade,max(22,shade-10)),width=1 if i%11 else randoms.randrange(1,6))
    bark.save(c.root/"textures"/"birch-bark.jpg",quality=92)


def broadleaf(name, templates):
    # Refit a leaf-bearing young tree into a mature, bare-trunk silhouette.
    birch = name.startswith("Silver birch")
    variant = int(name[-1])
    for n,(params,idx,attrs) in enumerate(templates[f"Sapling {variant%2}"]):
        a = {k:v.copy() for k,v in attrs.items()}
        pos = a["POSITION"]
        t = np.clip(pos[:,1]/4,0,1)
        radius = (1.55 if birch else 1.28) + .17*variant
        if "narrow" in name:
            radius *= .76
        pos[:,[0,2]] *= radius
        pos[:,1] = pos[:,1]*(2.17+.20*variant) + 2.98*smooth(0,.63,pos[:,1])
        pos[:,0] += (.17+.33*variant)*t*t
        pos[:,2] += .4*np.sin(t*4.2+variant)*t
        a["TEXCOORD_1"][:,0] *= 2.1
        if n==0:
            params = ("Dark bark","birch-bark.jpg",None,False,
                      (1.,1.,.98) if birch else (.44,.53,.42))
            a["TEXCOORD_0"] *= [2.4,6.]
            a["COLOR_0"] *= (.57+.43*smooth(0,.14,t))[:,None]
        else:
            a["COLOR_0"] *= [.93,.98,.79] if birch else [.76,.91,.86]
        yield params,idx,a


def dogrose(variant, leaf, flower):
    # Share a few complete bushes. Each arching cane bears alternate sprays
    # of five serrated leaflets and occasionally a single open rose at its tip.
    rng = random.Random(6031+variant)
    pick = rng.uniform
    up = np.array([0.,1.,0.])
    leaves, twigs = [], []
    bark = (.124,.076,.029)
    # Largest green leaf on the shared shrub_03 atlas, petiole to tip.
    uv = [(.025,.69),(.33,.69),(.33,.303),(.025,.303)]
    for i in range(24):
        a = i*2.4+pick(-.23,.23)
        axis = np.array([math.cos(a),0,math.sin(a)])
        side = np.array([-axis[2],0,axis[0]])
        reach = pick(.23,.82) if i%3 else pick(.69,.85)
        height = pick(1.47,1.88)-1.12*reach
        previous = -.12*up+.045*axis
        for j in range(1,9):
            t = j/8
            tip = axis*reach*t**1.5+up*(height*t+(.76*t-.12)*(1-t))
            tip += side*pick(-.032,.032)
            for across, normal in [(axis,side),(side,-axis)]:
                width = (.014-.011*t)*across
                twigs.append(([previous-width,previous+width,tip+width,tip-width],bark,normal))
            previous = tip
            if j==8:
                break
            angle = a+(-1)**j*pick(.61,1.98)
            out = np.array([math.cos(angle),0,math.sin(angle)])
            cross = np.array([-out[2],0,out[0]])
            shoot = (out+up*pick(-.34,.83))*pick(.108,.157)
            w = .002*cross
            twigs.append(([tip-w,tip+w,tip+shoot+w,tip+shoot-w],bark,up))
            for k in range(5):
                root = tip+shoot*(.3+.32*(k//2))
                direction = out if k==4 else .48*out+(-1)**k*.88*cross
                length = pick(.119,.186)
                span = .34*length*np.array([-direction[2],0,direction[0]])
                end = root+length*(direction+up*pick(-.69,.75))
                tint = np.array([.50,.97,.72])*pick(.71,1.)*(.44+.56*t)
                leaves.append(([root-span,root+span,end+span,end-span],tint,up-.55*direction))
        if rng.random() < .39:
            continue
        tilt = pick(.44,1.28)
        normal = up*math.cos(tilt)+axis*math.sin(tilt)
        across = axis*math.cos(tilt)-up*math.sin(tilt)
        radius = pick(.041,.064)
        pink = rng.choice([(.94,.15,.29),(.92,.33,.46),(.91,.075,.22)])
        centre = []
        for k in range(5):
            a = k*math.tau/5
            d = radius*(math.cos(a)*side+math.sin(a)*across)
            w = radius*(math.cos(a)*across-math.sin(a)*side)
            rim = tip+.24*radius*normal
            twigs.append(([tip,rim+.53*d-.48*w,rim+.92*d-.36*w,
                           rim+d,rim+.92*d+.36*w,rim+.53*d+.48*w],pink,normal))
            centre.append(tip+.26*d+.14*radius*normal)
        twigs.append((centre,(.98,.49,.032),normal))

    def batch(polygons, mat):
        points, normals, tints, coords, faces = [], [], [], [], []
        for corners, tint, n in polygons:
            start = len(points)
            for i in range(2,len(corners)):
                faces.extend((start,start+i-1,start+i))
            points.extend(corners)
            normals.extend([n/np.linalg.norm(n)]*len(corners))
            tints.extend([tint]*len(corners))
            coords.extend(uv if mat==leaf else [(0.,0.)]*len(corners))
        # A shared bend curve keeps each flower on its cane in gusts.
        height = np.maximum(0,np.asarray(points)[:,1])
        return surface(mat,faces,POSITION=points,NORMAL=normals,TEXCOORD_0=coords,
                       TEXCOORD_1=np.outer(height**2,[.057,.015]),COLOR_0=tints)

    radius = max(math.hypot(x,z) for poly,_,_ in leaves+twigs for x,_,z in poly)
    return mesh(f"Dog rose {variant}",batch(leaves,leaf),batch(twigs,flower)),radius


def instances(stem, plants, templates, land):
    materials = {}
    ready = {}
    def species(name):
        parts = templates.get(name)
        if name.startswith(("Silver birch ","Aspen ")):
            parts = broadleaf(name, templates)
        assert parts is not None, name
        primitives = []
        for params, idx, attrs in parts:
            if params not in materials:
                materials[params] = material(*params)
            primitives.append(surface(materials[params],idx,**attrs))
        return mesh(name,*primitives)
    for kind, model, node, pos, rotation, scale in plants:
        if model!=stem:
            continue
        name = node.rsplit(" ",1)[0]
        # Leave wind clearance between this birch and the bathhouse eaves.
        if kind=="birch" and 11.8 < pos[0] < 13.5 and -7.5 < pos[2] < -5.:
            name = "Silver birch narrow "+name[-1]
        if name not in ready:
            ready[name] = species(name)
        # A few survey anchors lie above the bank, one by over a metre.
        # Seat only those roots. Rock anchors are centres, not root positions.
        x,y,z = pos
        h = float(sample(land,x,z))
        if kind!="rock" and y>h:
            pos = [x,h-(.12 if kind=="pine" else .04),z]
        place(ready[name],node,pos,rotation,scale)
    if stem=="understory":
        # A few banks of large ferns between the terrace piles. These are
        # instances of the existing woodland meshes, on the shaded slope.
        for i,x in enumerate([-5.3,-4.8,-3.6,-3.2,-1.7,-.24,.15,1.52,1.95,3.54,5.1]):
            z = -6.48+.38*math.sin(1.59*i)
            y = float(sample(land,x,z))-.052
            a = 1.7*i
            s = 1.45+.32*math.cos(1.5*i)
            name = "fern_02-2" if i%2 else "fern_02-3"
            place(ready[name],f"Shade fern {i}",[x,y,z],
                  [0,math.sin(a),0,math.cos(a)],[s,s*1.24,s])
        leaf = materials[templates["shrub_03-0"][0][0]]
        flower = material("Wildflowers",mask=True)
        roses = [dogrose(i,leaf,flower) for i in range(3)]
        for i,(x,z,r) in enumerate(ROSEHIPS):
            y = float(sample(land,x,z))
            assert y > WATER and sample(land,x,z,"sand") < .2
            index,radius = roses[i%len(roses)]
            a = 1.18*i
            place(index,f"Dog rose bush {i}",[x,y,z],[0,math.sin(a),0,math.cos(a)],
                  [r/radius,r*(1+.12*math.sin(i*1.37)),r/radius])
    if stem=="trees":
        # Retain shared local templates used exclusively along the water.
        for kind, _, node, *_ in plants:
            name = node.rsplit(" ",1)[0]
            if kind in ("pine","sapling") and name not in ready:
                ready[name] = species(name)


def blades(mat, name, height, count, colour):
    points,normal,uv,flex,tints,faces = [],[],[],[],[],[]
    for _ in range(count):
        a = rand(0,math.tau)
        c0,s0 = math.cos(a),math.sin(a)
        radius = rand(.01,.20)
        h = height*rand(.52,1.26)
        w = rand(.004,.012)
        lean = rand(.1,.8)*h
        tint = np.array(colour)*rand(.72,1.16)
        k = len(points)
        for t,side in [(0,-1),(0,1),(.6,-1),(.6,1),(1,0)]:
            dx = w*side*(1-.46*t)
            r = radius+lean*t*t
            points.append((r*c0-s0*dx,h*t-.055*(1-t)-.3*lean*t**4,r*s0+c0*dx))
            normal.append((-.6*c0,.8,-.6*s0))
            uv.append((.5+.5*side,1-t))
            flex.append((t*h*.09,t*h*.06))
            tints.append(tint*(.24+.73*t))
        faces.extend(k+i for i in (0,1,2,2,1,3,2,3,4))
    return mesh(name,surface(mat,faces,POSITION=points,NORMAL=normal,TEXCOORD_0=uv,
                             TEXCOORD_1=flex,COLOR_0=tints))


def meadow(land, plants):
    mat = material("Meadow grasses",mask=True)
    grass = [blades(mat,f"Bentgrass {i}",.23+.022*i,54,(.105,.195,.04)) for i in range(6)]
    for _, model, label, p, q, scale in plants:
        if model=="flowers":
            place(grass[int(label.split()[1])],label,p,q,scale)
    # Long blades catch light just above the break in the slope. Respect
    # the sandy openings, especially the one below the central deck.
    for i in range(52):
        x = -6.6+i*.246
        z = -6.92+.3*math.sin(2.4*x)+.16*math.cos(10*x)
        if sample(land,x,z-.56,"sand")>.24:
            continue
        y = float(sample(land,x,z))-.05
        a = 2.4*i
        height = 1.82+.7*math.sin(3.2*x)
        place(grass[i%6],f"Woodland grass {i}",[x,y,z],
              [0,math.sin(a),0,math.cos(a)],[1.16,height,1.16])
    # Clusters of cornflowers and oxeye daisies alongside the open shore.
    mat = material("Wildflowers",mask=True)
    points,normal,uv,flex,tints,faces = [],[],[],[],[],[]
    def petal(coords,colour):
        k = len(points)
        for i,p in enumerate(coords):
            points.append(p)
            normal.append((0,1,0))
            uv.append((i%2,i//2))
            flex.append((max(0,p[1])*.08,max(0,p[1])*.03))
            tints.append(colour)
        faces.extend([k,k+1,k+2,k,k+2,k+3])
    for patch in range(6):
        for _ in range(21):
            x,z = rand(-.37,.37),rand(-.31,.31)
            h = rand(.14,.37)
            u,v = x+rand(-.074,.074),z+rand(-.09,.09)
            petal([(x-.002,-.04,z),(x+.002,-.04,z),(u+.002,h,v),(u-.002,h,v)],(.047,.14,.012))
            tint = RNG.choice([(.74,.72,.56),(.82,.79,.70),(.13,.22,.69),(.46,.13,.47)])
            for j in range(6):
                a = j*math.pi/3
                dx,dz = math.cos(a)*.021,math.sin(a)*.021
                petal([(u,h,v),(u+.48*dx-.27*dz,h+.002,v+.48*dz+.27*dx),
                       (u+dx,h+.008,v+dz),(u+.48*dx+.27*dz,h+.002,v+.48*dz-.27*dx)],tint)
            petal([(u+a,h+.003,v+b) for a,b in [(-.006,0),(0,.006),(.006,0),(0,-.006)]],
                  (.88,.48,.032))
        label = f"Flowers {patch}"
        group = mesh(label,surface(mat,faces,POSITION=points,NORMAL=normal,TEXCOORD_0=uv,
                                   TEXCOORD_1=flex,COLOR_0=tints))
        for n in range(22):
            x = rand(-8.4,5.9)
            z = rand(-7.42,-6.42) if n<12 else rand(9.4,13.2)
            y = float(sample(land,x,z))
            a = rand(0,math.pi)
            s = rand(.7,1.3)
            place(group,f"{label} {n}",[x,y-.025,z],[0,math.sin(a),0,math.cos(a)],[s,s,s])
        points,normal,uv,flex,tints,faces = [],[],[],[],[],[]


def windthrow(land):
    f.node = "Deadwood"
    bark = material("Fallen wood","knotted_pine_bark_diff_1k.jpg","knotted_pine_bark_nor_gl_1k.jpg")
    for x,z in [(-24,-5.7),(-8.2,12.4),(7.7,11.3),(14.6,-8.8),(18.3,-13.8),(-22.2,-16.5)]:
        dx,dz = rand(1.6,3.8),rand(-1.6,1.6)
        a = np.array((x,float(sample(land,x,z))+.08,z))
        b = np.array((x+dx,float(sample(land,x+dx,z+dz))+.05,z+dz))
        c.tube(bark,a,b,.16,.09,n=10)
        for _ in range(5):
            p = a+(b-a)*rand(.11,.93)
            c.tube(bark,p,p+[rand(-.4,.4),rand(.12,.32),rand(-.5,.5)],.038,.017,n=6)

def distant(land):
    # Share a single material and draw per tile across conifers, birch,
    # shoreline scrub and grasses. Each silhouette faces the centre of the site.
    mat = material("Distant needles","taiga-silhouettes.png",mask=True)
    pos,uv,norm,flex,tints,faces = [],[],[],[],[],[]

    def card(px,pz,y,sprite,scale,half,tilt,hue,bend,base=.996):
        r = math.hypot(px-PIER_X,pz+12)
        dx,dz = -(pz+12)/r,(px-PIER_X)/r
        k = len(pos)
        for side,t in [(-1,0),(1,0),(1,1),(-1,1)]:
            reach = side*half+tilt*t
            pos.append([px+dx*reach,y+scale*t,pz+dz*reach])
            uv.append(((sprite+.5+.49*side)/8,base-(base-.004)*t))
            norm.append((-.28*dz,.96,.28*dx))
            tints.append(np.clip(hue*(.49+.51*t),0,1))
            flex.append((bend*t,.025*t))
        faces.extend([k,k+1,k+2,k,k+2,k+3])

    grid = np.random.default_rng(2160)
    x,z = np.meshgrid(np.arange(-147,141,2.),np.arange(-194,60,2.))
    x,z = (axis.ravel()+grid.uniform(-.88,.88,axis.size) for axis in (x,z))
    h = sample(land,x,z)
    slope = np.hypot(sample(land,x+1,z)-h,sample(land,x,z+1)-h)
    distance = np.hypot(x-PIER_X,z+12)
    density = .61+.26*np.sin(.18*x+.14*z)+.27*np.cos(.21*z-.12*x)
    use = (h > WATER+.35)&(slope<1.05)&(distance>31)&(distance<175)
    use &= (z<-21)|(np.abs(x)>32)|(z>25)
    use &= grid.random(x.size)<density*(.62+.38*smooth(.4,4.,h-WATER))
    for px,pz,y,r in zip(x[use],z[use],h[use],distance[use]):
        grove = math.cos(.15*px+.22*pz)+.8*math.sin(.31*px-.25*pz)
        deciduous = y<WATER+4.4 and grove>.72
        sprite = RNG.randrange(4,6) if deciduous else RNG.randrange(4)
        scale = (12+2.85*grove)*rand(.66,1.22)*min(1,.32+(y-WATER)*.125)
        half = scale*rand(.145,.213)
        tilt = rand(-.065,.065)*scale
        # Keep the low slopes warmer and the receding ridge blue-green.
        ridge = min(1,max(0,(r-96)/46))
        hue = np.array([.94+.08*grove-.22*ridge, .97-.12*ridge, .72-.08*grove+.38*ridge])
        card(px,pz,y-.65,sprite,scale+.45,half,tilt,hue*rand(.66,1.11),.18)

    # Follow the measured contour around each bay. Leave exposed gaps
    # between drifts of sedge and low willows to show the slopes behind.
    x,z = np.meshgrid(np.arange(-57,55,.56),np.arange(-124,-22,.56))
    x,z = (axis.ravel()+grid.uniform(-.26,.26,axis.size) for axis in (x,z))
    h = sample(land,x,z)
    clump = np.sin(.41*x+.22*z)+np.cos(.21*x-.33*z)+.74*np.sin(.79*x+.72*z)
    bank = (h>WATER-.16)&(h<WATER+.83)&((z< -39)|(abs(x)>27))
    bank &= grid.random(x.size)<.33+.36*clump
    for px,pz,y,group in zip(x[bank],z[bank],h[bank],clump[bank]):
        shrub = y>WATER+.06 and group>.76 and RNG.random()<.32
        scale = rand(.98,2.52) if shrub else rand(.42,1.13)
        sprite = RNG.choice((4,5)) if shrub else RNG.choice((6,7))
        colour = np.array([.72,.87,.61] if shrub else [.70,.71,.55])*rand(.61,1.09)
        card(px,pz,y-.2,sprite,scale,rand(.36,.59)*scale,rand(-.16,.16)*scale,
             colour,.06,.65 if shrub else .996)
    patches("Far spruce",mat,faces,POSITION=np.array(pos),TEXCOORD_0=np.array(uv),
            NORMAL=np.array(norm),COLOR_0=np.array(tints),TEXCOORD_1=np.array(flex))


def reeds(land):
    mat = material("Meadow grasses",mask=True)
    groups = [blades(mat,"Reeds",h,57,(.088,.154,.038)) for h in (.82,1.25)]
    f.node = "Cattails"
    stem = c.mat("Rush stem","727e35",0,.91)
    head = c.mat("Reed head","724528",0,.84)
    count = 0
    for cx in [-23.,-21.,-18.2,12.4,15.8,19.7]:
        x = np.array([rand(cx-1.42,cx+1.42) for _ in range(24)])
        # Find the contour on each side independently. No reeds on open sand.
        dry,wet = np.full_like(x,-16.),np.full_like(x,-39.)
        for _ in range(13):
            mid = (dry+wet)/2
            exposed = sample(land,x,mid)>WATER
            dry = np.where(exposed,mid,dry)
            wet = np.where(exposed,wet,mid)
        z = wet-np.array([rand(.12,1.16) for _ in wet])
        for px,pz,y in zip(x,z,sample(land,x,z)):
            if not WATER-.36<y<WATER or sample(land,px,pz,"sand")>.15:
                continue
            angle = rand(0,math.pi)
            s = rand(.75,1.34)
            place(RNG.choice(groups),f"Reeds {count}",[px,y,pz],
                  [0,math.sin(angle),0,math.cos(angle)],[s,s,s])
            count += 1
            if RNG.random()<.48:
                top = y+rand(.81,1.29)*s
                c.tube(stem,(px,y-.04,pz),(px+.08,top,pz),.007,n=4)
                c.tube(head,(px+.08,top,pz),(px+.095,top+.15,pz),.016,n=6)
    assert count>20


def pier(land):
    f.node = "Pier"
    posts = material("Pier posts","pine_bark_diff_1k.jpg","pine_bark_nor_gl_1k.jpg")
    beams = c.mat("Pier beams","8b785d",0,.95,"oak_veneer_01_diff_1k.jpg")
    sill = c.mat("Pier sill","b29d85",0,.91,"oak_veneer_01_diff_1k.jpg")
    bolts = c.mat("Deck screws","4c443b",.73,.46)
    board = [c.mat(f"Pier planks {i}",tone,0,.84,"oak_veneer_01_diff_1k.jpg")
             for i,tone in enumerate(["d5dbe2","ced0d5","dfdcda","bbc4ca"])]
    top = WATER+.30

    def timber(mat,center,size):
        coords = f.texcoords[f.node,mat]
        start = len(coords)
        c.box(mat,center,size)
        # The oak grain runs down the image. Align it with each long face.
        offset = rand(0,1)
        coords[start:] = [(b*.81+offset,a*.62+offset) for a,b in coords[start:]]

    # A buried toe board and short returns meet the sloping sand on all sides.
    foot = float(sample(land,np.linspace(PIER_X-.78,PIER_X+.78,25),PIER_Z-.56).min()-.14)
    timber(sill,(PIER_X,(top-.05+foot)/2,PIER_Z-.041),(1.56,top-.05-foot,.082))
    angles = np.arange(12)*math.tau/12
    for side in (-1,1):
        x = PIER_X+.59*side
        timber(sill,(PIER_X+.736*side,(top-.05+foot)/2,PIER_Z-.321),(.076,top-.05-foot,.478))
        timber(beams,(x,top-.15,PIER_Z-3.53),(.20,.2,6.9))
        for z,sign in [(PIER_Z,1),(PIER_Z-7,-1)]:
            c.tube(bolts,(x,top-.026,z-sign*.003),(x,top-.026,z+sign*.003),.011,n=8)
        for i in range(5):
            z = PIER_Z-.23-1.63*i
            bed = sample(land,x+.106*np.cos(angles),z+.106*np.sin(angles))
            start = min(float(bed.min())-.33,top-.48)
            c.tube(posts,(x,start,z),(x,top-.24,z),.106,.094,n=12)
            assert start<bed.min()-.30
    pitch = (7+.006)/42
    for i in range(42):
        z = PIER_Z-pitch*i-(pitch-.006)/2
        timber(RNG.choice(board),(PIER_X,top-.025,z),(1.56,.05,pitch-.006))
        for x in (PIER_X-.59,PIER_X+.59):
            c.tube(bolts,(x,top-.002,z),(x,top+.001,z),.009,n=6)


def bake(src):
    RNG.seed(12020)
    for filename,size in [("garden.bin",481*701*3),("lake.bin",361*275*3),("lake-depth.bin",512*444)]:
        path = src/filename
        target = ASSETS/filename
        if path.is_file() and path.resolve()!=target.resolve():
            assert path.stat().st_size==size
            shutil.copyfile(path,target)
        assert target.stat().st_size==size
    plants = plants_from(src/"flora.csv")
    with np.load(src/"site.npz") as site, np.load(src/"lake-terrain.npz") as basin:
        land, normal = terrain(site,basin,plants)
    templates = {}
    for stem in ["trees","understory","rocks"]:
        templates.update(library(stem))
    white_bark()
    sand_grains()
    for stem in ["trees","understory","rocks","flowers","windthrow","ground","lake-shore"]:
        begin()
        if stem in ("trees","understory","rocks","lake-shore"):
            instances(stem,plants,templates,land)
        if stem=="flowers":
            meadow(land,plants)
        if stem=="windthrow":
            windthrow(land)
        if stem in ("ground","lake-shore"):
            soil(land,normal,stem=="lake-shore")
        if stem=="lake-shore":
            distant(land)
            reeds(land)
            pier(land)
        save(stem)


if __name__=="__main__":
    bake(Path(sys.argv[1]) if len(sys.argv)>1 else ASSETS/"source")
