"""Replant the lake house after foreshore.py. Keep the rear woodland intact.

The first bake caches the original garden_groves.py inputs in ../shore-sources.
On a fresh checkout, use the six GLBs from assets/world/nature at 09ea002
(paths, windthrow, trees, rocks, understory and flowers) for this cache.
"""
from math import tau
import shutil

import numpy as np
import garden_detail as garden
from garden_groves import world
import lake
from lake import c, f, smooth
from foreshore import height
from shore_grade import sand


SOURCES = c.root.parents[2]/"shore-sources"
BACK = 5.2


def source(stem):
    file = SOURCES/(stem+".glb")
    if not file.exists():
        d = c.raw("nature/"+stem)
        if not d["asset"]["extras"].get("groves") or d["asset"]["extras"].get("lakeHouse"):
            raise ValueError(f"Missing original garden model {file}")
        file.parent.mkdir(exist_ok=True)
        shutil.copyfile(c.root/"nature"/file.name,file)
    return c.raw(str(file.with_suffix("")))


def compact(stem):
    # Discard the old buffers for meadow tiles and paving below the new beach.
    # Keep the source template numbering used by lake.py and the leaf atlases.
    d = f.doc
    nodes = [node for node in d["nodes"] if "mesh" in node]
    for i,node in enumerate(nodes):
        node["name"] = d["meshes"][node["mesh"]]["name"]+" "+str(i)
    d["nodes"] = nodes
    d["scenes"][0]["nodes"] = list(range(len(nodes)))
    d["asset"]["extras"].pop("gardenDetail",None)
    d["asset"]["extras"]["lakeHouse"] = True
    if stem in ("trees","rocks"):
        return
    keep = {n["mesh"] for n in nodes}
    if stem=="understory":
        keep.update(range(11))
    models = []
    for i in sorted(keep):
        attrs,tri = garden.source(i)
        used,idx = np.unique(tri,return_inverse=True)
        models.append((d["meshes"][i]["name"],c.prim(i)["material"],idx,
                       {key:v[used] for key,v in attrs.items()}))
    remap = {i:j for j,i in enumerate(sorted(keep))}
    for n in nodes:
        n["mesh"] = remap[n["mesh"]]
    views = d["bufferViews"]
    blob = f.blob
    f.blob = bytearray()
    d.update(meshes=[],accessors=[],bufferViews=[])
    for image in d["images"]:
        if "bufferView" in image:
            v = views[image["bufferView"]]
            i = v.get("byteOffset",0)
            image["bufferView"] = lake.view(blob[i:i+v["byteLength"]])
    for label,material,idx,attrs in models:
        lake.mesh(label,material,idx,**attrs)


def rear_path():
    for node in f.doc["nodes"]:
        i = node["mesh"]
        xyz = c.vertices(i)
        z = xyz[:,2]
        if i in (0,1):
            # Each original slab has six bevel rings and a separate centre.
            stride = (360,168)[i]
            centres = z[-(len(z)//(stride+1)):] < 5.48
            c.remove(i,np.r_[np.repeat(centres,stride),centres])
        elif i==3:
            c.remove(i,z<BACK)
            xyz[:,1] -= .041*(1-smooth(5.28,5.62,z))
        elif i==4:
            c.remove(i,np.repeat(z.reshape(-1,18).min(1)<5.4,18))
        else:
            node.pop("mesh")


def windthrow():
    # Leave full logs with their cut ends. Two trunks cross the grading line.
    for node in f.doc["nodes"]:
        if "mesh" not in node:
            continue
        i = node["mesh"]
        z = c.vertices(i)[:,2]
        j = np.arange(len(z))
        if i==1:
            c.remove(i,((j>=169)&(j<325))|(j>=559))
        elif i==17:
            c.remove(i,((j>=26)&(j<52))|(j>=64))
        elif i in (12,28):
            c.remove(i,j<(679 if i==12 else 78))
        elif z.max()<BACK:
            node.pop("mesh")


def rear_only(stem):
    for node in f.doc["nodes"]:
        if "mesh" not in node:
            continue
        i = node["mesh"]
        x,_,z = node.get("translation",[0,0,0])
        if x or z:
            if z<BACK:
                node.pop("mesh")
        elif stem=="understory":
            c.remove(i,c.vertices(i)[:,2]<BACK)
        else:
            node.pop("mesh")


def clearance(x,z):
    # Keep a continuous opening from the boats to the east side of the apron.
    result = np.inf
    for a,b,u,v in [(-4.5,4.5,-6,9),(6.5,11.8,-5,-.4),(4.4,6.6,-4.75,-2.95),
                    (-6.7,-4.5,-4.85,-2.16),(-13,-6.7,-4.7,-3.2),
                    (-17.80,-11.5,-7.95,-3.05),(-11.5,-10,-8,-4.7),
                    (-19.48,-9.95,-15.4,-10.90),(-15.6,-9.95,-18.3,-15.4),
                    (-13.0,-9.95,-10.90,-10.28)]:
        dx = np.maximum(a-x,x-b)
        dz = np.maximum(u-z,z-v)
        result = np.minimum(result,np.maximum(dx,dz))
    return result


def sample_ring(x,z,radius,field):
    phi = np.arange(12)*tau/12
    return field(x[:,None]+radius[:,None]*np.cos(phi),z[:,None]+radius[:,None]*np.sin(phi))


def trees(rng):
    # Scots pines on the two crests, pale birches in light gaps, aspen and
    # spruce-shaped young pines descending to the fringe of the sand.
    pine = [0,4,8,12,16,24,28,48,52,54]
    birch,aspen = [85,86,87],[82,83,84]
    young = [56,58,60,62,68,72,78]
    stand = [
        (-14.55, .28, 16, .95),(-15.27,1.73,87,.95),(-14.18,3.83,85,.84),
        (-16.93,-1.61,86,1.13),(-18.82,-.79,4,1.12),(-20.94,-4.13,52,1.03),
        (-21.77,-6.38,85,.93),(-20.33,-8.89,87,.71),
        (-17.12,-17.73,86,.66),(-16.95,-16.47,62,.85),(-18.05,-17.26,16,.86),
        (-21.1,-13.6,4,.93),(-20.93,-16.54,87,.71),(-22.32,-15.28,62,1.16),
        (-11.67,.43,16,.81),(-9.85,1.16,87,.85),(-7.54,-.74,86,.77),
        (-12.97,2.50,62,1.11),(-10.68,-1.35,60,.75),(-6.88,1.64,56,.74),
        (-7.27,3.95,85,.80),(-10.16,4.81,12,.73),
        (7.68,2.38,16,.83),(9.05,3.72,86,1.07),(10.56,1.72,85,.72),
        (13.47,-2.62,16,1.08),(14.31,-4.89,87,1.13),(12.47,-6.97,85,.83),
        (10.13,-6.72,86,.74),(15.36,-8.14,8,.95),(16.88,-9.24,82,.89)]
    for cx,cz,r,count,species in [
            (-18.7,2.3,4.6,15,pine+aspen),(-22.86,-4.1,3.2,12,pine),
            (-22.44,-10.88,3.7,10,aspen+birch),(-10.86,1.45,3.3,7,young),
            (15.8,1.66,4.4,12,pine+birch),(17.65,-5.7,3.4,10,pine),
            (15.94,-10.9,3.6,8,birch+aspen),(10.62,-8.14,2.3,4,aspen),
            (-16.4,.74,5.2,19,young),(-21.8,-9.9,4.4,17,young),
            (12.68,1.52,5.9,20,young),(14.7,-8.75,5.9,20,young)]:
        small = species is young
        for _ in range(count*8):
            angle = rng.uniform(0,tau)
            width = r*np.sqrt(rng.random())
            x,z = cx+width*np.cos(angle),cz+width*np.sin(angle)
            if not (-24.96<x<18.96 and -13.91<z<BACK-.25):
                continue
            if clearance(x,z)<(.9 if small else 1.65) or (-14.4<x<8.4 and z<0):
                continue
            if any((x-u)**2+(z-v)**2<(.83 if small else 1.97)**2 for u,v,_,_ in stand):
                continue
            i = int(rng.choice(species))
            s = rng.uniform(.68,1.19)
            if 64<=i<82:
                s *= .43
            stand.append((x,z,i,s))
            count -= 1
            if count==0:
                break
    x,z,_,s = np.transpose(stand)
    damp = sample_ring(x,z,.41*s,sand).max(1)
    low = sample_ring(x,z,.33*s,height).min(1)
    for (a,b,i,scale),wet,y in zip(stand,damp,low):
        if wet>.11:
            continue
        yaw = rng.uniform(0,tau)
        width = scale*rng.uniform(.77,1.08)
        high = scale*rng.uniform(.89,1.16)
        if i==16:
            high = max(1.02,high)
        if i>=82 and clearance(a,b)<2.35:
            width = min(width,.44*clearance(a,b))
        models = [i] if i>=82 else [i,i+1]
        # Set the crown width against both roofs and the two flights of stairs.
        for _ in range(6):
            node = dict(translation=[a,y-.065,b],rotation=[0,np.sin(yaw/2),0,np.cos(yaw/2)],
                        scale=[width,high,width])
            u,h,v = np.vstack([world(node,k) for k in models]).T
            if not (((clearance(u,v)<.26)&((h<4.8)|(u< -11)))|(sand(u,v)>.18)).any():
                for model in models:
                    lake.place(model,a,y-.065,-b,yaw,width,high,width)
                break
            width *= .84


def scatter(rng):
    # Break the apron of vegetation into interlocking tongues: grass in open
    # light, fern colonies on shaded ledges, low shrubs beneath the decks.
    x,z = np.meshgrid(np.arange(-24.6,18.9,.30),np.arange(-17.6,BACK-.17,.30))
    x,z = (q.ravel()+rng.uniform(0,.29,q.size) for q in (x,z))
    soil,wet = height(x,z),sand(x,z)
    margin = clearance(x,z)
    cliff = (x> -9.82)&(x<12.5)&(z< -4.91)&(soil<-.96)
    cliff |= (abs(x)<4.4)&(z< -3.72)&(soil< -1.16)
    shade = np.sin(1.30*x+.41*z)+.71*np.cos(1.25*z-.37*x)+.43*np.sin(3.41*x-1.77*z)
    forest = (x< -13)|(x>11.8)
    keep = (wet<.025)&((margin>.16)|cliff)&(z<BACK)
    keep &= (z> -13.7)|((x> -22.85)&(x< -19.6))
    keep &= ~((abs(x+5.95)<.72)&(z>4.92))
    return np.array([a[keep] for a in (x,z,soil,margin,cliff,shade,forest)])


def rocks(rng,site):
    x,z,y,margin,cliff,shade,forest = site
    chosen = []
    for a,b,scale in [(-22,-7.1,1.),(-16.8,-1.7,.58),(-14.9,3.5,.4),
                      (-8.2,-6.,.76),(-5.6,-6.65,.53),(-2.21,-6.88,.41),(2.62,-6.5,.64),
                      (5.82,-5.95,.58),(9.82,-6.7,.71),(12.9,-4.95,.84),(15.52,2.6,.68),
                      (16.88,-9.78,.82),(-20.81,-11.96,.89),(-15.51,-9.78,.41),
                      (-21.75,-15.80,.65),(-9.54,.21,.56),(-6.03,-.73,.32)]:
        for j in range(5):
            r = scale if j==0 else scale*rng.uniform(.13,.56)
            offset = rng.normal(0,.65) if j else 0
            dist = np.hypot(x-a-offset,z-b-.47*offset-rng.normal(0,.25))
            ok = ((margin>1.27*r+.12)|((cliff>0)&(y+r<-.63)&(x-1.42*r> -9.91)))&(dist<1.46)
            if not ok.any():
                continue
            k = np.argmin(np.where(ok,dist,np.inf))
            chosen.append((x[k],z[k],r,y[k]))
    x,z,r,y = np.transpose(chosen)
    wet = sample_ring(x,z,r*1.4,sand).max(1)
    for a,b,w,h,m in zip(x,z,r,y,wet):
        if m>.09:
            continue
        i = 1 if w<.28 else int(rng.choice([0,2,3]))
        lake.place(i,a,h-.24*w,-b,rng.uniform(.64,1.58),w,w*rng.uniform(.73,1.17),w*(1 if i==1 else .65))


def understory(rng,site):
    x,z,y,margin,cliff,shade,forest = site
    # Narrow fronds on the lip give way to larger ferns and wild shrubs
    # lower down. Leave the line of sight from the deck to the water open.
    density = np.where(cliff,.68,np.where(forest,.19,.28))
    keep = rng.random(len(x))<density*(.80+.35*shade)
    model = rng.choice([2,3,4,5,6,7,8,9,10],len(x),p=[.12,.21,.23,.06,.06,.04,.08,.08,.12])
    woody = (rng.random(len(x))<.21)&(shade>.24)&((margin>1.23)|((cliff>0)&(y< -1.98)))
    model[woody] = rng.integers(0,2,woody.sum())
    width = rng.uniform(.73,1.62,len(x))
    width[woody] *= .64
    width[~woody & (cliff>0)] *= .84
    radius = np.array([1.21,1.26,.62,.40,.39,.11,.16,.13,.14,.14,.15])[model]*width
    keep &= (margin>radius+.15)|((cliff>0)&(y+radius<-.51)&(x-radius> -9.90))
    keep &= sample_ring(x,z,radius,sand).max(1)<.12
    for a,b,h,s,i in zip(x[keep],z[keep],y[keep],width[keep],model[keep]):
        lake.place(int(i),a,h-.036*s,-b,rng.uniform(0,tau),s,s*rng.uniform(.74,1.13),s)

    # A staggered belt of taller shrubs below the kitchen covers the cut.
    # The smaller front rank leaves a gap for the stove and the log rack.
    for row in (0,1):
        x = np.linspace(-18.37,-12.71,12)+rng.uniform(-.17,.17,12)
        z = -8.82-.78*row+.11*np.sin(x*3.1)+rng.uniform(-.06,.06,12)
        for a,b,h in zip(x,z,height(x,z)):
            s = min(rng.uniform(.54,.91),.73*clearance(a,b))
            if s<.31 or sand(a,b)>.02:
                continue
            tall = (1.22 if row else 1.48)+.22*np.sin(2.42*a)
            lake.place(int(rng.integers(2)),a,h-.11,-b,rng.uniform(0,tau),s,tall,s)


def meadow(rng,site):
    x,z,y,margin,cliff,shade,forest = site
    # Separate fine fescues on the sunny crest from the heavier grasses
    # pinning the steep soil beneath the terrace. Root each blade on the grade.
    n = np.where(cliff,39,np.where(forest,2,11))
    n = np.rint(n*np.clip(.73+.32*shade,.08,1.4)).astype(int)
    ids = np.repeat(np.arange(len(n)),n)
    u = x[ids]+rng.normal(0,.097,len(ids))
    v = z[ids]+rng.normal(0,.084,len(ids))
    h = height(u,v)
    mask = (sand(u,v)<.04)&(v<BACK)&((clearance(u,v)>.22)|((cliff[ids]>0)&(u> -9.56)&(h< -1.04)))
    root = np.stack([u[mask],h[mask]-.018,v[mask]],axis=1)
    lush = cliff[ids[mask]]
    size = rng.uniform(.10,.31,len(root))*(1+.76*lush)
    tone = rng.choice([[.123,.207,.037],[.22,.27,.059],[.084,.178,.018],
                       [.053,.129,.034],[.172,.146,.062]],len(root),p=[.28,.19,.24,.22,.07])
    for band in np.unique(np.floor(root[:,0]/6)):
        select = np.floor(root[:,0]/6)==band
        parts = []
        garden.grass(parts,root[select],rng,size[select],tone[select])
        ix,attrs = garden.combine(parts)
        a,h,b = attrs["POSITION"].T
        under = (a> -9.81)&(b< -4.86)&(h<-.48)
        bad = ((clearance(a,b)<.155)&~under)|(sand(a,b)>.1)
        ix = ix.reshape(-1,18)[~bad.reshape(-1,8).any(1)]
        lake.place(lake.mesh("Bankside grasses "+str(int(band)),4,ix,**attrs))

    # Low, uneven moss cushions cling to damp ledges. Sample the whole
    # underside so the rim disappears into the soil even on a steep face.
    keep = (cliff>0)&(shade<.54)&(x> -9.72)&(rng.random(len(x))<.55)
    a,b = x[keep].repeat(6),z[keep].repeat(6)
    a += rng.normal(0,.14,len(a))
    b += rng.normal(0,.105,len(b))
    ok = (sand(a,b)<.01)&(a> -9.7)&((a> -6.03)|(b< -5.10))
    a,b = a[ok,None,None],b[ok,None,None]
    r = rng.uniform(.046,.22,a.shape)
    theta = np.linspace(0,tau,10)[None,None,:]+rng.uniform(0,tau,a.shape)
    t = np.array([.01,.57,.86,1])[None,:,None]
    rad = r*t*(1+.104*np.cos(5*theta+3*a))
    u,v = a+rad*np.cos(theta),b+rad*np.sin(theta)*.67
    floor = height(u,v)
    h = floor + (.042+.21*r)*(1-t**2.5)-.026*t
    p = np.stack([u,h,v],axis=-1)
    normal = garden.unit(np.cross(np.gradient(p,axis=2),np.gradient(p,axis=1)))
    colour = rng.choice([[.105,.157,.022],[.119,.133,.037],[.068,.097,.012],[.064,.141,.029]],len(a))
    tint = colour[:,None,None,:]*(1.05-.67*t[...,None])*rng.uniform(.69,1.21,(*h.shape,1))
    lake.place(lake.mesh("Bank moss",4,garden.grid(h.shape).reshape(-1,3)[:,::-1],
                         POSITION=p.reshape(-1,3),NORMAL=normal.reshape(-1,3),COLOR_0=tint.reshape(-1,3),
                         TEXCOORD_1=np.zeros((h.size,2)),TEXCOORD_0=np.zeros((h.size,2))))


def flowers(rng):
    # The same folded petals and veined leaves as the garden. Place little
    # colonies along the top of the bank and between the rocks below it.
    plots = [
        (-5.06,4.27,11,"white"),(-6.73,4.87,14,"blue"),(-7.57,2.77,9,"gold"),
        (-14.14,1.37,16,"rose"),(-11.98,-2.46,15,"white"),(-8.14,-2.19,16,"blue"),
        (-16.62,-10.19,14,"white"),(-14.75,-10.17,9,"gold"),(-18.07,-8.74,13,"rose"),
        (-20.43,-12.43,12,"blue"),(-19.93,-14.,10,"white"),(-6.33,-.71,8,"white"),
        (-9.3,-5.56,13,"white"),(-8.54,-6.61,12,"gold"),(-6.83,-5.83,10,"blue"),
        (-4.65,-6.63,12,"white"),(-2.27,-6.81,10,"blue"),(.41,-6.13,11,"gold"),
        (3.17,-6.63,13,"white"),(5.3,-6.11,14,"rose"),(7.23,-6.67,12,"gold"),
        (9.13,-6.74,16,"blue"),(11.98,-6.25,8,"white"),(12.6,-1.15,15,"rose"),
        (6.2,1.8,14,"white"),(7.65,.5,9,"gold"),(9.78,.61,12,"blue")]
    x,z,kind = np.transpose([(rng.normal(a,.34),rng.normal(b,.21),k)
                             for a,b,n,k in plots for _ in range(n)])
    x,z = x.astype(float),z.astype(float)
    y = height(x,z)
    keep = (sand(x,z)<.01)&(clearance(x,z)>.37)&(z<BACK-.16)
    root = np.stack((x,y-.032,z),1)[keep]
    kind = kind[keep]
    length = rng.uniform(.26,.55,(len(root),1)) * np.where(kind=="rose",1.33,1.)[:,None]
    drift = rng.normal(0,.09,root.shape).clip(-.132,.132)
    drift[:,1] = 0
    axis = np.array([0,1,0])
    tip = root + length*axis + drift
    raw = {"POSITION":tip,"TEXCOORD_1":length*[.16,.061]}
    parts = []
    for species in ("white","gold","blue","rose"):
        garden.blossoms(parts,raw,species,kind==species,rng)
    t = np.linspace(0,1,7)[None,:,None,None]
    a = np.linspace(0,tau,6)[None,None,:,None]
    stalk = root[:,None,None,:]+length[:,None,None,:]*t*axis+drift[:,None,None,:]*t*t
    normal = np.cos(a)*[1,0,0]+np.sin(a)*[0,0,1]
    wind = raw["TEXCOORD_1"][:,None,None,:]
    garden.draw_patch(parts,stalk+.0022*normal,[.049,.135,.015],wind*t,[.5,.992],normal)
    t = np.linspace(0,1,5)[None,None,:,None,None]
    w = np.linspace(-1,1,3)[None,None,None,:,None]
    a = rng.uniform(0,tau,(len(root),5,1,1,1))
    side = np.sin(a)*[1,0,0]+np.cos(a)*[0,0,1]
    leaf = stalk[:,1:6,None]+.081*side*t+.039*t*t*axis
    leaf = leaf + np.cross(side,axis)*.014*w*(.04+np.sin(t*3.1))-.003*w*w*axis
    garden.draw_patch(parts,leaf,[.073,.176,.025]*(.33+.67*t),
                      (wind*np.linspace(1/6,5/6,5)[None,:,None,None])[:, :,None],garden.chart(t,w))
    ix,attrs = garden.combine(parts)
    lake.place(lake.mesh("Lakeside wildflowers",0,ix,**attrs))


def bake():
    rng = np.random.default_rng(76392)
    site = scatter(rng)
    for name in ("paths","windthrow","trees","rocks","understory","flowers"):
        d = source(name)
        if name=="paths":
            rear_path()
        elif name=="windthrow":
            windthrow()
        else:
            rear_only(name)
            if name=="trees":
                trees(rng)
            elif name=="rocks":
                rocks(rng,site)
            elif name=="understory":
                understory(rng,site)
                meadow(rng,site)
            else:
                flowers(rng)
        compact(name)
        assert d["nodes"] and len({n["name"] for n in d["nodes"]})==len(d["nodes"])
        if name in ("paths","windthrow"):
            assert all(c.vertices(n["mesh"])[:,2].min()>=BACK for n in d["nodes"])
        triangles = sum(d["accessors"][p["indices"]]["count"]//3 for n in d["nodes"]
                        for p in d["meshes"][n["mesh"]]["primitives"])
        print(name,len(d["nodes"]),"nodes,",triangles,"triangles")
        f.save("nature/"+name)


if __name__=="__main__":
    bake()
