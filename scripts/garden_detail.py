"""Bake the close garden after cottage.py. Re-running replaces the detail pass.

The original mesh descriptors and backing data stay in each GLB, so rebuilding
the deterministic embellishments needs neither a backup nor a git checkout.
"""
from copy import deepcopy
from math import tau
import numpy as np
from PIL import Image
import lake as l
from lake import c, f, mix, smooth


def unit(a):
    return a / np.maximum(1e-10,np.linalg.norm(a,axis=-1,keepdims=True))


def source(i):
    p = c.prim(i)
    return ({k:c.data(a).copy() for k,a in p["attributes"].items()},
            c.data(p["indices"]).reshape(-1,3).copy())


def replace(i,indices,**attrs):
    prim = l.primitive(c.prim(i)["material"],indices,**attrs)
    f.doc["meshes"][i]["primitives"] = [prim]


def grid(shape):
    *_,w = shape
    q = np.arange(np.prod(shape)).reshape(shape)[...,:-1,:-1].ravel()
    return q[:,None]+[0,w,w+1,0,w+1,1]


def draw_patch(parts, pos, tint, bend, uv, normal=None):
    if normal is None:
        normal = unit(np.cross(np.gradient(pos,axis=-3),np.gradient(pos,axis=-2)))
    shape = pos.shape[:-1]
    def column(a,n):
        return np.broadcast_to(a,(*shape,n)).reshape(-1,n)
    parts.append((grid(shape),column(pos,3),column(normal,3),column(tint,3),column(bend,2),column(uv,2)))


def combine(parts):
    offset = np.cumsum([0]+[len(p[1]) for p in parts[:-1]])
    idx = np.concatenate([(p[0]+off).ravel() for p,off in zip(parts,offset)])
    attrs = {key:np.concatenate([p[j] for p in parts]) for j,key in enumerate(
        ("POSITION","NORMAL","COLOR_0","TEXCOORD_1","TEXCOORD_0"),1)}
    attrs["COLOR_0"] = attrs["COLOR_0"].clip(0,1)
    return idx,attrs


def chart(t,w,petal=False):
    return np.concatenate(np.broadcast_arrays(.014+.96*t,(.727 if petal else .244)+.223*w),-1)


def vein_texture(rand):
    # Shared neutral texture modulates genetic colour, with different
    # venation on leaflets and petals. Reserve the bottom row for stems.
    t,w = np.meshgrid(np.linspace(0,1,1024),np.linspace(-1,1,512))
    fleck = rand.normal(0,.026,t.shape)
    lateral = np.sin(2*tau*(5*t-1.42*abs(w)+.19*w*w))
    leaves = (.92-.11*abs(w)+.075*np.exp(-(w/.054)**2)
              -.092*np.exp(-((abs(w)-.087)/.048)**2)+.087*lateral**9+fleck)
    channels = 32*w*(.33+t)+.7*np.sin(t*7)
    petals = .953-.109*np.cos(channels)**16-.036*np.cos(channels*2.35)+fleck*.55
    pixels = np.vstack([leaves,petals])
    pixels[-20:,:] = 1
    name = "garden-veins.jpg"
    Image.fromarray((255*pixels).clip(0,255).astype("u1")).save(f.ROOT/"textures"/name,quality=95)
    image = l.put("images",dict(uri="../textures/"+name))
    tex = l.put("textures",dict(source=image))
    f.doc["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"] = dict(index=tex)


def blossoms(parts,attrs,kind,select,rand):
    # A head can straddle two mesh tiles, the shared central vertex is
    # emitted once. Keep its flex and position attached to the original stem.
    anchor = attrs["POSITION"][select,None,None,None,:]
    count = len(anchor)
    if not count:
        return
    petals,spread,diameter,tone = {
        "rose":(5,.76,.101,[.94,.131,.217]),
        "blue":(11,.29,.081,[.095,.198,.91]),
        "gold":(13,.253,.088,[.99,.53,.058]),
        "white":(16,.211,.082,[1,.984,.914])
    }[kind]
    rose,blue = kind=="rose",kind=="blue"
    shape = (count,1,1,1,1)
    r = .5*diameter*rand.uniform(.72,1.26,shape)
    normal = rand.normal(0,.37,(*shape[:-1],3))
    normal[...,1] = 1
    n = unit(normal)
    u = unit(np.cross(n,[0,0,1]))
    v = np.cross(n,u)
    bend = attrs["TEXCOORD_1"][select,None,None,None,:]
    centre = anchor-n*r*.21
    phase = rand.uniform(0,tau,shape)
    pink = rand.uniform(.49,1.52,shape)
    colour = np.broadcast_to(tone,normal.shape).copy()
    if rose:
        colour[...,1:] *= pink
    elif blue:
        colour[...,0:2] *= pink
    # Young, inward curling petals form a second, more upright whorl.
    for layer in range(2 if rose or blue else 1):
        a = phase+(np.arange(petals)[:,None,None,None]+layer*.49)*tau/petals
        a += rand.uniform(-.041,.041,a.shape)
        forward = u*np.cos(a)+v*np.sin(a)
        sideways = np.cross(n,forward)
        t = np.linspace(0,1,6)[None,:,None,None]
        w = np.linspace(-1,1,7 if blue else 5)[None,None,:,None]
        length = (.155+.87*t-.12*t**3*w*w)*rand.uniform(.9,1.13,a.shape)
        if blue:
            length -= .16*np.cos(w*4.7)**2*t**5
        width = spread*w*(.082+np.sin(t*2.41)**1.28)
        roll = rand.uniform(-.09,.09,a.shape)
        cup = rand.uniform(.22,.56,a.shape) if rose else rand.uniform(-.05,.26,a.shape)
        lift = (cup+.22*layer)*t+.12*t*w*w-.085*np.sin(t*5)+roll*w+.036*np.sin(9*w)*t*t
        pos = centre+r*((1-.39*layer)*(forward*length+sideways*width)+lift*n)
        shade = (.37+.64*smooth(0,.71,t)+.087*w*w)*rand.uniform(.82,1.12,a.shape)
        draw_patch(parts,pos,colour*shade,bend,chart(t,w,True))
    # Convex receptacle, with raised florets spiralling out from its centre.
    a = phase-np.linspace(0,tau,14)[None,None,:,None]
    radial = u*np.cos(a)+v*np.sin(a)
    h = np.array([-.28,-.04,.11,.21])[:,None,None]
    rad = np.array([.055,.245,.238,.012])[:,None,None]
    base = np.array([.09,.028,.16] if blue else [.98,.44,.022])
    draw_patch(parts,centre+r*(h*n+rad*radial),base*(.73+1.6*h),bend,[.5,.992],
               unit(n*(.45+4*h)+radial))
    t = np.arange(17)[:,None,None,None]/17
    phi = phase+t*17*2.4
    direction = u*np.cos(phi)+v*np.sin(phi)
    q = centre+r*(n*(.215-.104*t)+direction*np.sqrt(t)*.235)
    size = r*.033
    pos = q + size*(np.array([0,2])[:,None,None]*n+np.array([-1,1])[None,:,None]*np.cross(n,direction))
    draw_patch(parts,pos,[.39,.33,.79] if blue else [1,.75,.098],bend,[.5,.992],unit(n-direction))


def blooms(i,rand,seen):
    attrs,tri = source(i)
    pos,cc = attrs["POSITION"],attrs["COLOR_0"]
    # Recover the centre of each species by its authored pollen colour.
    at = lambda rgb: np.max(np.abs(cc-rgb),axis=1)<.0001
    gold = at([1,.51,.008])
    blue = at([.04,.013,.126])
    centres = {}
    for j in np.flatnonzero(gold|blue):
        key = tuple(pos[j])
        if key in seen:
            continue
        seen.add(key)
        if blue[j]:
            kind = "blue"
        elif i>=31:
            kind = "rose"
        else:
            local = cc[np.linalg.norm(pos-pos[j],axis=1)<.049]
            kind = "white" if np.any((local[:,0]>.6)&(local[:,2]>.5)) else "gold"
        centres.setdefault(kind,[]).append(j)
    # Keep tile-clipped leaves and the original stem skeleton. Sweep each
    # complete five-point leaflet into a folded blade with a curved midrib.
    keep = ~((cc[:,0]>.59)|(cc[:,2]>.105))[tri].any(axis=1)
    k = tri[:,0]
    start = np.flatnonzero(keep & (tri[:,1]==k+1) & (tri[:,2]==k+2))
    start = start[start+3<len(tri)]
    pattern = np.array([[0,1,2],[0,3,1],[2,1,4],[1,3,4]])
    offset = np.arange(4)
    start = start[np.all(tri[start[:,None]+offset]==k[start,None,None]+pattern,axis=(1,2))]
    keep[start[:,None]+offset] = False
    parts = []
    if keep.any():
        ids,idx = np.unique(tri[keep],return_inverse=True)
        parts.append((idx,pos[ids],unit(attrs["NORMAL"][ids]),cc[ids]*[.74,.72,.83],
                      attrs["TEXCOORD_1"][ids],np.tile([.5,.992],(len(ids),1))))
    if len(start):
        ix = k[start]
        root,mid,left,right,tip = pos[ix[:,None]+np.arange(5)].transpose(1,0,2)[:, :,None,None,:]
        t = np.linspace(0,1,7)[:,None,None]
        w = np.linspace(-1,1,3)[None,:,None]
        width = (right-left)*.47
        centre = mix(root,tip,t)+4*t*(1-t)*(mid-(root+tip)*.5)
        leaf = centre+width*w*(.018+np.sin(np.pi*t)**.77)
        leaf[:,:,:,1] -= .16*abs(w[:,:,0])*np.linalg.norm(width,axis=-1)*np.sin(np.pi*t[:,:,0])
        tint = cc[ix+1,None,None,:]*(.48+.65*t+.048*w)
        wind = attrs["TEXCOORD_1"]
        bend = mix(wind[ix,None,None,:],wind[ix+4,None,None,:],t)
        draw_patch(parts,leaf,tint,bend,chart(t,w))
    for kind,select in centres.items():
        blossoms(parts,attrs,kind,select,rand)
    idx,attrs = combine(parts)
    replace(i,idx,**attrs)


def grass(parts,roots,rand,scale,tone):
    n = len(roots)
    if not n:
        return
    up = np.array([0,1,0])
    a = rand.uniform(0,tau,(n,1,1,1))
    out = np.concatenate([np.cos(a),np.zeros_like(a),np.sin(a)],axis=-1)
    t = np.array([0,.44,.76,1])[:,None,None]
    w = np.array([-1,1])[None,:,None]
    height = scale[:,None,None,None]
    reach = height*rand.uniform(.18,1.04,a.shape)
    breadth = rand.uniform(.0018,.0048,a.shape)
    bend = height*t*[.19,.084]
    p = roots[:,None,None,:]+up*(height*t-.014*(1-t)-.55*reach*t**4)
    p += out*reach*t**1.65
    p = p+np.cross(up,out)*w*(1-.985*t**1.7)*breadth
    normal = unit(up-out*(1.12-.98*t))
    tint = tone[:,None,None,:]*(.17+.95*t)
    draw_patch(parts,p,tint,bend,[.5,.992],normal)


def fescue(i,rand,soil):
    attrs,tri = source(i)
    p = attrs["POSITION"][tri]
    roots = p[:,:2].mean(axis=1)
    tone = attrs["COLOR_0"][tri[:,2]]*[.82,.8,1.]
    height = np.linalg.norm(p[:,2]-roots,axis=1)*rand.uniform(1,2.1,len(p))
    roots[:,1] = soil(roots[:,0],roots[:,2])-.003
    parts = []
    grass(parts,roots,rand,height,tone)
    idx,attrs = combine(parts)
    replace(i,idx,**attrs)


def garden_soil():
    # Read the actual stretched ground below each shoulder. At the porch
    # the Z steps also change with X, so interpolate along each column.
    d = c.raw("nature/ground")
    p = np.vstack([c.vertices(i) for i in range(len(d["meshes"]))])
    p = np.unique(p[(abs(p[:,0])<13)&(p[:,2]>-22.81)&(p[:,2]<16)],axis=0)
    xs = np.unique(p[:,0])
    rows = []
    for x in xs:
        q = p[p[:,0]==x]
        rows.append(q[q[:,2].argsort()][:,[2,1]].T)
    def soil(x,z):
        hi = np.searchsorted(xs,x).clip(1,len(xs)-1)
        lo = hi-1
        def heights(cols):
            y = np.empty_like(x)
            for col in np.unique(cols):
                mask = cols==col
                y[mask] = np.interp(z[mask],*rows[col])
            return y
        return mix(heights(lo),heights(hi),(x-xs[lo])/(xs[hi]-xs[lo]))
    return soil


def verges(path,soil,rand):
    # Fan the grass away from the borders. Exclude both branches at a
    # fork, the steps and the apron of the gazebo.
    points = []
    for side in [0,-1]:
        rim = path[:,side]
        direction = unit(rim-path[:,3])
        direction[:,1] = 0
        along = np.cross(direction,[0,1,0])
        n = len(rim)
        roots = rim+direction*rand.uniform(.069,.31,(n,1))+along*rand.uniform(-.041,.041,(n,1))
        points.extend(roots)
    x,_,z = np.transpose(points)
    a = (x-6.7)*np.cos(.56)+(z+13.42)*np.sin(.56)
    b = (z+13.42)*np.cos(.56)-(x-6.7)*np.sin(.56)
    keep = (z> -21.85)&~((abs(a-2.05)<3.34)&(abs(b-.65)<2.36))
    keep &= ~((abs(x-2.46)<1.17)&(z>9)&(z<12.08))
    keep &= ~((abs(z+2.735)<.77)&(x> -5.55)&(x<0))
    keep &= ~((abs(x)<4.83)&(z> -6.2)&(z<9.5))
    dist = np.hypot(x[:,None]-path[:,3,0],z[:,None]-path[:,3,2])
    keep &= (dist.min(axis=1)>.55)&(rand.random(len(x))<.79)
    x,z = x[keep],z[keep]
    y = soil(x,z)
    # Several distinct clumps share the same draws and bend with the
    # neighbouring flowers. A few new shoots carry pale seed heads.
    models = []
    for k in range(6):
        n = 52
        local = np.zeros((n,3))
        local[:,[0,2]] = rand.normal(0,.044,(n,2))
        height = rand.uniform(.051,.175,n)
        tone = rand.choice([[.092,.217,.024],[.137,.213,.041],[.24,.23,.069],[.051,.109,.013]],
                           size=n,p=[.35,.27,.12,.26])
        parts = []
        grass(parts,local,rand,height,tone*(.74+.11*k))
        if k%2:
            p = local[:5,None,None]+[0,-.017,0]
            t = np.array([0,.5,.75,.91,1])[:,None,None]
            w = np.array([-1,1])[None,:,None]
            d = rand.uniform([-.058,.16,-.058],[.058,.29,.058],(5,1,1,3))
            p = p+t*d+[.017,0,0]*t*t
            width = np.array([.0012,.0012,.0011,.005,.0004])[:,None,None]
            tint = mix(np.array([.064,.122,.021]),np.array([.47,.375,.133]),smooth(.68,.92,t))
            for shift in [[1,0,0],[0,0,1]]:
                draw_patch(parts,p+shift*w*width,tint,t*[.055,.026],[.5,.992])
        idx,attrs = combine(parts)
        models.append(l.mesh("Bentgrass "+str(k),0,idx,**attrs))
    for a,h,b in zip(x,y,z):
        scale = rand.uniform(.65,1.28)
        model = models[rand.integers(len(models))]
        l.place(model,a,h-.01,-b,rand.uniform(0,tau),scale,scale,scale)


def litter(path,soil,rand):
    # Dry needles and curled birch leaves accumulate on the woodland
    # side of the border. On the gravel only fine chips escape the edging.
    parts = []
    for leaves,amount in [(False,1750),(True,540)]:
        row = rand.integers(len(path),size=amount)
        side = rand.choice([0,6],size=amount)
        p = path[row,side]
        away = unit(p-path[row,3])
        p = p+away*rand.uniform(.11,.64,(amount,1))
        p += np.cross(away,[0,1,0])*rand.uniform(-.087,.087,(amount,1))
        mask = (p[:,2]>-21.42)&(p[:,2]<2.7)&(np.sin(p[:,0]*3+p[:,2]*1.73)>rand.uniform(-2,1.05,amount))
        p = p[mask]
        n = len(p)
        t = np.linspace(0,1,6 if leaves else 3)[:,None,None]
        w = np.linspace(-1,1,3 if leaves else 2)[None,:,None]
        a = rand.uniform(0,tau,(n,1,1,1))
        side = np.concatenate([np.cos(a),np.zeros_like(a),np.sin(a)],axis=-1)
        reach = rand.uniform(.032,.119,a.shape)*t
        width = .015*(.042+np.sin(t*3.1)) if leaves else .0012*(1-.88*t)
        pos = p[:,None,None,:]+side*reach+np.cross(side,[0,1,0])*width*w
        rise = .002+.011*(abs(w)+t*t-.64*t) if leaves else .002+.0013*np.sin(t*3)
        floor = soil(pos[...,0].ravel(),pos[...,2].ravel()).reshape(pos.shape[:-1])
        pos[...,1] = floor+rise[...,0]
        palette = [[.19,.079,.023],[.25,.17,.041],[.064,.044,.014],[.12,.072,.037]]
        tint = rand.choice(palette,size=n)[:,None,None,:]*(.6+.53*t)
        draw_patch(parts,pos,tint,[0,0],chart(t,w) if leaves else [.5,.992])
    idx,attrs = combine(parts)
    l.place(l.mesh("Fallen needles and leaves",0,idx,**attrs))


def flowers(rand,path,soil):
    vein_texture(rand)
    seen = set()
    for i,m in enumerate(f.doc["meshes"]):
        if m["name"].startswith("Fescue"):
            fescue(i,rand,soil)
        else:
            blooms(i,rand,seen)
    assert len(seen)==752
    verges(path,soil,rand)
    litter(path,soil,rand)


def stone(i,sides,steps,rand):
    # Recover the three original profiles per stone and round the
    # shoulder. Lift individual grains without changing the walking level.
    attrs,_ = source(i)
    xyz = attrs["POSITION"].reshape(-1,9*sides,3)
    bottom = xyz[:,:4*sides:4]
    outer = xyz[:,3:4*sides:4]
    inner = xyz[:,8*sides:]
    centre = inner.mean(axis=1,keepdims=True)
    def subdivide(loop):
        a = loop[:,:,None,:]
        p = mix(a,np.roll(a,-1,axis=1),np.arange(steps)[:,None]/steps)
        p = p.reshape(len(loop),-1,3)
        return p*.82+.09*(np.roll(p,1,axis=1)+np.roll(p,-1,axis=1))
    bottom,outer,inner = map(subdivide,(bottom,outer,inner))
    detail = [.0045,.0031,.00072][i]
    offset = rand.normal(0,.64,inner.shape)*detail
    outer += offset
    inner += .7*offset
    lip = mix(outer,inner,.34)
    lip[:,:,1] += .004 if i!=2 else .0012
    shoulder = mix(bottom,outer,.83)
    inside = mix(inner,centre,.43)
    inside[:,:,1] += rand.uniform(-.0014,.0016,inside.shape[:-1])
    rings = np.stack([bottom,shoulder,outer,lip,inner,inside],axis=1)
    n,count,w,_ = rings.shape
    tangent = np.roll(rings,-1,axis=2)-np.roll(rings,1,axis=2)
    normal = unit(np.cross(tangent,np.gradient(rings,axis=1)))
    uv = rings[:,:,:,[0,2]].copy()
    uv[:,:2] += normal[:,:2,:,[0,2]]*(rings[:,2:3,:,1:2]-rings[:,:2,:,1:2])
    uv = uv*.96+rand.uniform(-.82,.82,(n,1,1,2))
    tint = attrs["COLOR_0"].reshape(n,9*sides,3)[:,-1,None,None,:]
    light = np.array([.21,.43,.69,.85,.96,1])[:,None,None]
    x,y,z = np.moveaxis(rings,-1,0)
    lichens = smooth(.34,1.36,np.cos(x*7.7+z*2.7)+.62*np.sin(z*12.3-x*21.2))
    moss = (.36 if i==1 else .13)*lichens[:,:,:,None]
    tone = tint*light*rand.uniform(.89,1.07,(n,count,w,1))
    tone *= mix(np.ones(3),np.array([.42,.84,.29]),moss)
    # The same ring vertices are shared all the way around the bevel.
    rows = np.arange(n*count*w).reshape(n,count,w)
    v = rows[:,:-1].ravel()
    u = np.roll(rows,-1,axis=2)[:,:-1].ravel()
    wall = np.column_stack([v,u,u+w,v,u+w,v+w])
    cap = rows[:,-1]
    centres = np.arange(n)[:,None]+rows.size
    fan = np.stack([cap,np.roll(cap,-1,axis=1),np.broadcast_to(centres,cap.shape)],-1)
    def close(a):
        return np.vstack([a.reshape(-1,a.shape[-1]),a[:,-1].mean(axis=1)])
    replace(i,np.r_[wall.ravel(),fan.ravel()],POSITION=close(rings),
            NORMAL=unit(close(normal)),TEXCOORD_0=close(uv),COLOR_0=close(tone).clip(0,1))


def chips(path,rand):
    # A thin band of loose grit just inside each curb. Anchor it to
    # the gravel ribbon, including the stretched joints at the forks.
    count = 4640
    row = rand.integers(len(path),size=count)
    side = rand.choice([0,6],size=count)
    x = path[row,side]
    axis = path[row,3]-x
    margin = rand.triangular(.051,.109,.212,(count,1))
    p = x+unit(axis)*margin+np.cross(unit(axis),[0,1,0])*rand.uniform(-.048,.048,(count,1))
    radius = (.003+.021*rand.random((count,1,1))**2.6)
    a = np.arange(6)*tau/6+rand.uniform(0,tau,(count,1,1))
    h = np.array([-.91,.24,.63])[:,None]
    u = np.array([1,.95,.46])[:,None]*rand.uniform(.79,1.16,(count,1,6))
    pos = np.stack([radius*u*np.cos(a),np.broadcast_to(h*radius,u.shape),
                    radius*u*np.sin(a)*rand.uniform(.52,.98,(count,1,1))],axis=-1)
    pos += p[:,None,None,:]
    norm = unit(np.stack([np.cos(a)*u,np.broadcast_to(h+.61,u.shape),np.sin(a)*u],axis=-1))
    tint = rand.choice([[.44,.37,.31],[.73,.69,.65],[.25,.284,.31],[.31,.28,.21]],size=count)
    clr = np.broadcast_to(tint[:,None,None,:]*(.62+.49*h[...,None]),pos.shape)
    rows = np.arange(count*18).reshape(-1,3,6)
    v = rows[:,:-1].ravel()
    u = np.roll(rows,1,axis=2)[:,:-1].ravel()
    wall = np.column_stack([v,u,u+6,v,u+6,v+6])
    cap = rows[:,-1,0,None]+[0,2,1,0,3,2,0,4,3,0,5,4]
    pts = pos.reshape(-1,3)
    l.place(l.mesh("Loose gravel",0,np.r_[wall.ravel(),cap.ravel()],POSITION=pts,
                   NORMAL=norm.reshape(-1,3),TEXCOORD_0=pts[:,[0,2]]*1.6,COLOR_0=clr.reshape(-1,3)))


def paths(rand,path,soil):
    for i,(sides,steps) in enumerate([(10,6),(7,4),(5,1)]):
        stone(i,sides,steps,rand)
    attrs,tri = source(3)
    x,_,z = attrs["POSITION"].T
    grain = .072*np.sin(9*x+12*z)+.095*np.cos(1.7*x-2.14*z)
    attrs["COLOR_0"] *= (.82+grain)[:,None]
    replace(3,tri,**attrs)
    chips(path,rand)


def bake(name,build,soil,path):
    c.begin()
    stem = "nature/"+name
    d = c.raw(stem)
    extras = d["asset"]["extras"]
    original = extras.pop("gardenDetail",None)
    if original:
        f.doc = d = {"asset":d["asset"],**original}
        del f.blob[d["buffers"][0]["byteLength"]:]
    # Descriptors only. The original accessors refer to unchanged ranges
    # in the GLB and never add duplicate vertex buffers on the GPU.
    extras["gardenDetail"] = deepcopy({k:v for k,v in d.items() if k!="asset"})
    build(np.random.default_rng(74621),path,soil)
    assert len(set(m["name"] for m in d["meshes"]))==len(d["meshes"])
    triangles = 0
    for node in d["nodes"]:
        p = c.prim(node["mesh"])
        count = d["accessors"][p["attributes"]["POSITION"]]["count"]
        assert all(d["accessors"][i]["count"]==count for i in p["attributes"].values())
        triangles += d["accessors"][p["indices"]]["count"]//3
    f.save(stem)
    print(name,len(f.blob),"bytes,",len(d["nodes"]),"nodes,",triangles,"triangles")


if __name__=="__main__":
    soil = garden_soil()
    c.raw("nature/paths")
    path = c.vertices(3).reshape(-1,7,3).copy()
    bake("paths",paths,soil,path)
    bake("flowers",flowers,soil,path)
