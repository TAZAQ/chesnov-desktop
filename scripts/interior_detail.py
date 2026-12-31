"""Fine interior pass after cottage.py. Rebuild only the interiors with
python scripts/interior_detail.py (same NumPy/Pillow requirements).
"""
from math import sin, cos, pi, tau
import numpy as np
from PIL import Image
import furniture as f


def unit(a):
    return a / np.maximum(1e-12, np.linalg.norm(a, axis=-1, keepdims=True))


def grid(m, pos, uv=None, normal=None):
    """Emit one indexed, smooth patch with a metric UV chart."""
    rows, cols, _ = pos.shape
    if normal is None:
        normal = unit(np.cross(np.gradient(pos, axis=1), np.gradient(pos, axis=0)))
    if uv is None:
        def distance(axis):
            delta = np.diff(pos, axis=axis, prepend=pos.take([0], axis=axis))
            return np.cumsum(np.linalg.norm(delta, axis=2), axis=axis)
        uv = np.stack((distance(1), -distance(0)), -1)
    v, n, idx = f.batches[f.node, m]
    base = np.arange(rows * cols).reshape(rows, cols)[:-1, :-1] + len(v)
    tris = base[..., None] + [0, 1, cols+1, 0, cols+1, cols]
    v.extend(pos.reshape(-1, 3).tolist())
    n.extend(normal.reshape(-1, 3).tolist())
    idx.extend(zip(tris.ravel().tolist()))
    f.texcoords[f.node, m].extend(uv.reshape(-1, 2).tolist())


def cord(m, path, r, axis, n=8):
    """Sweep a circular welt along a closed loop, retaining the seam for UVs."""
    tangent = unit(np.roll(path, -1, 0) - np.roll(path, 1, 0))
    u = unit(np.cross(tangent, axis))
    v = np.cross(tangent, u)
    t = np.linspace(0, tau, n + 1)[:, None]
    normal = u[:, None] * np.cos(t) + v[:, None] * np.sin(t)
    tube = path[:, None] + r * normal
    grid(m, np.vstack((tube, tube[:1])), normal=np.vstack((normal, normal[:1])))


def outline(w, d, r, steps=8, straight=0):
    """Rounded rectangle, counterclockwise in the XZ plane."""
    points = []
    for k, (x, z) in enumerate(((1,1), (-1,1), (-1,-1), (1,-1))):
        for a in np.linspace(k*pi/2, (k+1)*pi/2, steps+1):
            points.append((x*(w/2-r)+r*cos(a), 0, z*(d/2-r)+r*sin(a)))
        for j in range(1, straight+1):
            u = 1 - 2*j/(straight+1)
            points.append((x*w/2, 0, z*(d/2-r)*u) if k%2
                          else (x*(w/2-r)*u, 0, z*d/2))
    return np.array(points)


def profile(m, x, z, sections):
    # Outer wall -> lip -> inner wall -> bottom. Keep the centre open for a drain.
    rings = [outline(w, d, r, 12) + (x, y, z) for y,w,d,r in sections]
    surface = np.array([np.vstack((ring, ring[0])) for ring in rings])
    grid(m, surface[:, ::-1])


def box(m, p, size, rotation, radius=None, cuts=2):
    """Project a six-sided grid onto the inner box plus its rolling radius."""
    half = np.array(size) / 2
    r = min(.82*half.min(), radius if radius is not None else min(.004, half.min()*.26))
    core = half-r
    q = np.linspace(0, r, cuts+1)
    def span(i):
        return np.r_[-core[i]-q[::-1], core[i]+q]
    for k in range(3):
        i, j = (k+1)%3, (k+2)%3
        a, b = np.meshgrid(span(i), span(j))
        for sign in (-1, 1):
            cube = np.empty((*a.shape, 3))
            cube[..., i], cube[..., j], cube[..., k] = a*sign, b, half[k]*sign
            base = cube.clip(-core, core)
            normal = unit(cube-base)
            points = base + r*normal
            # The veneer runs along V. Cut each rail from a different part of a board.
            short, long = (i,j) if half[i] < half[j] else (j,i)
            chart = points[..., [short,long]] + (p[short]+p[k]*.39, p[long])
            grid(m, points @ rotation + p, chart, normal @ rotation)


def soft(m, p, size, exponent, rotation, n):
    """Superellipsoid from cube patches, avoiding pole triangles and pinched UVs."""
    q = np.linspace(-1, 1, n+1)
    a, b = np.meshgrid(q, q)
    power = 2/exponent
    for k in range(3):
        for side in (-1, 1):
            cube = np.empty((*a.shape, 3))
            cube[..., k] = side
            cube[..., (k+1)%3], cube[..., (k+2)%3] = a*side, b
            v = cube / np.linalg.norm(cube, ord=power, axis=2, keepdims=True)
            normal = unit(np.sign(v)*abs(v)**(power-1) / size)
            grid(m, v*(np.array(size)/2) @ rotation + p, normal=normal @ rotation)


def cushion(m, piping, p, size, tilt, loose=False):
    """Boxed foam with two welts, or a sewn pillow with a single pinched edge."""
    w, h, d = size
    rot = np.array([[1,0,0],[0,cos(tilt),sin(tilt)],[0,-sin(tilt),cos(tilt)]])
    edge = .013 if loose else min(.033, h*.18)
    depth = h*.5 - edge
    phase = 13*p[0]+23*p[2]
    # Creases run into the filling from the edge, with shorter ripples at the seam.
    def cover(points, side):
        x, y, z = np.moveaxis(points, -1, 0)
        u, v = x/(w*.5), z/(d*.5)
        rim = np.maximum(abs(u), abs(v))
        falloff = np.exp(-6 * (1-rim))
        crease = np.sin(33*u+3*v+phase) * np.sin(19*v+9*u+phase*.31)
        wrinkles = falloff * (crease+.38*np.sin(56*v-22*u+.5*phase))
        pillow = (1-u*u).clip(0,1)*(1-v*v).clip(0,1)
        if loose:
            y = side * (depth * pillow**.53 + edge*.25) + .005*wrinkles
            x = x * (.955+.045*v*v)
            z = z * (.943+.057*u*u)
        else:
            y = y + side*(edge*.51*pillow + .003*wrinkles)
            x = x + .0013*wrinkles*u
            z = z + .0013*wrinkles*v
        return np.stack((x,y,z), -1) @ rot + p
    if loose:
        a, b = np.meshgrid(np.linspace(-w/2,w/2,77), np.linspace(-d/2,d/2,77))
        square = np.stack((a,np.zeros_like(b),b), -1)
        for side in (-1,1):
            grid(m, cover(square[::(-side)], side))
        border = np.vstack((square[0,:-1], square[:-1,-1], square[-1,:0:-1], square[:0:-1,0]))
        upper, lower = cover(border,1), cover(border,-1)
        band = np.stack((upper, lower))
        grid(m, np.concatenate((band,band[:,:1]),1))
        cord(piping, (upper+lower)*.5, .0036, rot[1])
        return
    radius = .058
    upper = []
    for side in (-1,1):
        rings = []
        # The same contour at all heights keeps the piping on the fabric.
        def loop(offset, y):
            return outline(w-2*offset,d-2*offset,radius-offset,6,40)+(0,y*side,0)
        for angle in np.linspace(0, pi/2, 8):
            rings.append(loop(edge*(1-cos(angle)), depth+edge*(sin(angle)-.54)))
        cord(piping, cover(rings[3],side), .003, rot[1])
        end = rings[-1]
        rings.extend(end*s for s in np.linspace(.975,.012,39)[:,None]*[1,0,1]+[0,1,0])
        rings.append(end*[.0002,1,.0002])
        face = cover(np.array(rings),side)
        upper.append(face[0])
        chart = np.array(rings)[...,[0,2]]
        grid(m, np.concatenate((face, face[:,:1]),1)[:,::-side],
             np.concatenate((chart,chart[:,:1]),1)[:,::-side])
    band = np.array(upper)
    grid(m, np.concatenate((band, band[:,:1]),1)[:,::-1])


def drape(m, hem, rod, z, side):
    u, v = np.meshgrid(np.linspace(0,1,193), np.linspace(0,1,57))
    # Gravity smooths the gathered pleats down towards the free hem.
    a = 14*pi*u + .31*np.sin(9*u+side) + v*.32*np.cos(21*u+v)
    x = -4.137 + (.045+.008*v)*np.sin(a) - .056*v*v + .003*np.sin(a*3+v)
    y = 2.533 - v*(1.63+.01*np.sin(11*u+side)+.005*np.cos(a))
    w = z + side*(.045+u*(.798+.023*v)+.009*np.sin(v*4+side))
    panel = np.stack((x,y,w), -1)
    grid(m, panel[:,::side])
    for edge in (panel[0], panel[-1], panel[:,0], panel[:,-1]):
        # A folded hem, slightly raised on the room side.
        grid(hem, np.stack((edge,edge+(0,.003,0.001),edge+(.003,.004,.002))))
    t = np.linspace(0, tau, 33)[:-1]
    for j in range(8):
        ring = np.stack((.023*np.sin(t),.023*np.cos(t),np.zeros_like(t)), -1)
        cord(rod, ring+(-4.135,2.535,z+side*(.045+j*.114)),.0032,f.Z)


def keycap(m, x, z, width, depth):
    # Doubleshot moulding, tapered flanks and a rolled shoulder beneath the legends.
    profile(m,x,z,[(y,width-d,depth-d,r) for y,d,r in [
        (.018,.0007,.0017), (.019,0,.0019), (.020,0,.002),
        (.030,.0027,.0019), (.0312,.0033,.0018),
        (.0319,.0042,.0018), (.0322,.0054,.0016), (.0322,.008,.0013)]])
    box(m,(x,.028,z),(width-.006,.008,depth-.006),np.eye(3),.00055,1)


def basin(m, metal, shadow, x, z, w, d, top, depth):
    """Single continuous rolled lip and visible bowl down to the waste fitting."""
    rings = [(top-.018,w-.005,d-.005,.022), (top-.004,w,d,.024),
             (top-.001,w-.003,d-.003,.025), (top,w-.009,d-.009,.027),
             (top,w-.063,d-.063,.046), (top-.002,w-.073,d-.073,.047),
             (top-.007,w-.078,d-.078,.048), (top-.014,w-.08,d-.08,.048)]
    for a in np.linspace(0,pi/2,10):
        inset = .091 + .064*(1-cos(a))
        rings.append((top-depth+.032*(1-sin(a)),w-inset,d-inset,.065))
    low = top-depth
    rings.extend([(low-.004,.149,.149,.072), (low-.008,.079,.079,.039)])
    profile(m,x,z,rings)
    def circle(y, diameter):
        return y,diameter,diameter,.499*diameter
    profile(metal,x,z,[circle(low-.009,.097),circle(low-.005,.091),
                       circle(low-.005,.074),circle(low-.012,.067)])
    profile(shadow,x,z,[circle(low-.013,.082), circle(low-.014,.002)])
    profile(metal,x,z,[circle(low-.014,.042), circle(low-.008,.041),
                       circle(low-.006,.037), circle(low-.006,.001)])


def texture(name):
    images = f.doc.setdefault('images', [])
    textures = f.doc.setdefault('textures', [])
    uri = '../textures/'+name+'.jpg'
    for i, t in enumerate(textures):
        if images[t['source']].get('uri') == uri:
            return dict(index=i)
    textures.append(dict(source=len(images)))
    images.append(dict(uri=uri))
    return dict(index=len(textures)-1)


def finishes():
    for m in f.doc['materials']:
        pbr = m['pbrMetallicRoughness']
        name = m.get('name')
        if name in ('Oiled elm','Walnut','Smoked elm','Cabin cedar'):
            m['normalTexture'] = texture('oak_veneer_01_nor_gl_1k')
            pbr['metallicRoughnessTexture'] = texture('oak_veneer_01_arm_1k')
            m['occlusionTexture'] = pbr['metallicRoughnessTexture']
            pbr['roughnessFactor'] = .97
        if name == 'Lime plaster':
            m['normalTexture'] = texture('white_plaster_02_nor_gl_1k')
            pbr['metallicRoughnessTexture'] = texture('white_plaster_02_arm_1k')
        if name in ('Cotton','Lagoon velvet','Twill ivory','Twill rust','Felt','White jersey',
                    'Navy twill','Ochre ripstop','Woven flax','Washed linen','Undyed linen','Sisal'):
            pbr['baseColorTexture'] = texture('interior-twill')
            m['normalTexture'] = texture('interior-twill-normal')
            pbr.pop('metallicRoughnessTexture', None)
            pbr['roughnessFactor'] = .91
            for i, channel in enumerate(pbr['baseColorFactor'][:3]):
                pbr['baseColorFactor'][i] = min(1,channel*1.16)
        if name in ('Honed limestone','Pearl porcelain'):
            pbr['baseColorTexture'] = texture('interior-stone')
            m['normalTexture'] = texture('interior-stone-normal')
            pbr['metallicRoughnessTexture'] = texture('interior-stone-arm')
            pbr['roughnessFactor'] = .68 if name == 'Honed limestone' else .83
        if name in ('Sage fronts','Fir green'):
            m['normalTexture'] = texture('interior-eggshell-normal')
            pbr['roughnessFactor'] = .43
        if name in ('Brushed steel','Champagne brass'):
            m['normalTexture'] = texture('interior-satin-normal')
            pbr['roughnessFactor'] = .35
            pbr['metallicFactor'] = .86
    for (node,m), uv in f.texcoords.items():
        v,n,idx = f.batches[node,m]
        assert len(v)==len(n)==len(uv) and len(idx)%3==0
        assert np.isfinite(v).all() and np.isfinite(n).all() and np.isfinite(uv).all()
        assert np.min(idx)>=0 and np.max(idx)<len(v)
        name = f.doc['materials'][m]['name']
        if name in ('Cotton','Navy twill','Ochre ripstop'):
            uv[:] = (np.array(uv)/.44).tolist()
        if name in ('Felt','White jersey','Lagoon velvet','Twill ivory','Twill rust'):
            uv[:] = (np.array(uv)/.29).tolist()


def swatches():
    """Seamless, authored 1K tiles. Normal maps are glTF tangent-space (+Y)."""
    rng = np.random.default_rng(774)
    side = 1024
    y, x = np.indices((side,side),dtype=np.float32)/side
    def noise(w, h=None):
        h = h or w
        a = rng.standard_normal((h,w)).astype(np.float32)
        # Interpolate periodically, including at the four tile corners.
        xx, yy = x*w, y*h
        i,j = xx.astype(int), yy.astype(int)
        fx, fy = xx-i, yy-j
        a = np.pad(a, ((0,1),(0,1)),mode='wrap')
        return (a[j,i]*(1-fx)+a[j,i+1]*fx)*(1-fy)+(a[j+1,i]*(1-fx)+a[j+1,i+1]*fx)*fy
    def save(name, value):
        image = Image.fromarray(value.clip(0,255).astype('uint8'))
        image.save(f.ROOT/'textures'/('interior-'+name+'.jpg'), quality=93, subsampling=0)
    def normal(name, height):
        dx = np.roll(height,1,1)-np.roll(height,-1,1)
        dy = np.roll(height,-1,0)-np.roll(height,1,0)
        save(name+'-normal',127.5+127.5*unit(np.stack((dx,dy,np.ones_like(dx)*2),-1)))
    # Alternating warp over two, under two. Reverse at each herringbone rib.
    u = x*128 + .045*noise(64,8)
    v = y*128 + .045*noise(8,64)
    crossing = np.sin((np.abs(u%16-8)+v)*pi/2)
    yarn = (np.cos(tau*u)*(1+crossing)+np.cos(tau*v)*(1-crossing))*.5
    nap = noise(1024)
    slub = noise(128,12)+noise(9,128)
    save('twill',229 + 14*yarn + 6*slub + 7*nap + 7*crossing + 3*noise(9))
    normal('twill',.32*yarn+.09*slub+.078*nap)
    dust = noise(1024)
    vein = np.exp(-13*abs(noise(6)+.52*noise(15)+.15*noise(48)+.055*noise(160)))
    pores = np.maximum(0,noise(265)+.41*dust-1.42)
    grain = noise(7)*6+noise(24)*4+noise(84)*3+noise(255)*3+dust*3
    save('stone',(233+grain-24*vein-29*pores)[...,None]*[1,.988,.963])
    save('stone-arm',np.stack((250-24*pores, 139+grain+24*pores, np.zeros_like(y)), -1))
    normal('stone',.0018*grain-.081*pores-.042*vein)
    normal('eggshell',.019*noise(560)+.012*noise(153)+.011*dust)
    normal('satin',.048*noise(750,10)+.026*noise(930,110)+.015*dust)


def replace_mesh(c, index, colors=None):
    """Retain the original material, node, pivot, and mesh order (bed height sampler)."""
    primitive = c.prim(index)
    key = f.node, primitive['material']
    v, n, ids = f.batches.pop(key)
    uv = f.texcoords.pop(key)
    assert len(v) == len(n) == len(uv) and len(ids)%3 == 0
    assert np.isfinite(v).all() and np.isfinite(n).all() and np.isfinite(uv).all()
    assert np.max(ids)<len(v) and np.min(ids)>=0
    attrs = dict(POSITION=f.accessor(v,'fff','VEC3'), NORMAL=f.accessor(n,'fff','VEC3'),
                 TEXCOORD_0=f.accessor(uv,'ff','VEC2'))
    if colors is not None:
        assert len(colors)==len(v)
        attrs['COLOR_0'] = f.accessor(colors,'fff','VEC3')
    primitive.update(attributes=attrs, indices=f.accessor(ids,'I','SCALAR'))


def timber(c):
    # The source texture contains 21 long boards. Sample a different run for
    # every plank, with staggered end joints and a 1.4 mm round-over.
    m = c.prim(0)['material']
    key = f.node,m
    rng = np.random.default_rng(411)
    width = 9/54
    box(m,(0,-.091,3.35),(9,.138,10.7),np.eye(3),.001,1)
    for i in range(54):
        start = -2
        while start<8.7:
            end = min(8.7, start+rng.uniform(.76,2.1) if start==-2 else start+rng.uniform(1.9,3.18))
            if 8.7-end < .45:
                end = 8.7
            center = (-4.5+(i+.5)*width,-.011,(start+end)*.5)
            v = f.batches[key][0]
            offset = len(v)
            box(m,center,(width-.0009,.022,end-start-.0008),np.eye(3),.0014,1)
            x, y, z = (np.array(v[offset:])-center).T
            u = (rng.integers(21)+.5+.928*x/width)/21
            f.texcoords[key][offset:] = np.stack((u+y*.05,z/3.76+rng.random()),-1).tolist()
            start = end
    replace_mesh(c,0)
    # Plane the visible faces of the timbers, keeping the previous window cuts.
    m = c.prim(3)['material']
    blocks = c.vertices(3).copy().reshape(-1,24,3)
    for i in np.unique(c.data(c.prim(3)['indices'])//24):
        pts = blocks[i]
        box(m,pts.mean(0),np.ptp(pts,axis=0),np.eye(3),.005,3)
    replace_mesh(c,3)


def desk(c):
    for i,r in ((0,.009),(4,.004)):
        mesh = c.prim(i)
        m = mesh['material']
        corners = c.vertices(i)[c.data(mesh['indices']).ravel()]
        size = np.ptp(corners,axis=0)
        origin = (corners.min(0)+corners.max(0))/2
        box(m,origin,size,np.eye(3),r,5)
        v = np.array(f.batches[f.node,m][0])-origin
        x,y,z = v.T
        # The oak runs the full 2.37 m span and wraps around the front bullnose.
        uv = np.array(f.texcoords[f.node,m])
        long = abs(np.array(f.batches[f.node,m][1])[:,0])<.72
        uv[long] = np.stack((z-y*np.sign(z), x),-1)[long]
        f.texcoords[f.node,m] = (uv/[1.38,2.53]+.5).tolist()
        replace_mesh(c,i)


def quilt(c, index, rows, cols):
    m = c.prim(index)['material']
    attrs = c.prim(index)['attributes']
    # Interpolate through every original anchor. Retain the drape on all four
    # sides and the fold underneath the cushions.
    def subdivide(a):
        u = np.linspace(0,len(a)-1,(len(a)-1)*4+1)
        ix = np.minimum(u.astype(int), len(a)-2)
        t = (u-ix)[:,None,None]
        ctrl = np.pad(a,((1,1),(0,0),(0,0)),mode='edge')
        a,b,d,e = (ctrl[ix+k] for k in range(4))
        return b+.5*t*(d-a+t*(2*a-5*b+4*d-e+t*(3*(b-d)+e-a)))
    def patch(attr):
        a = c.data(attrs[attr])[:rows*cols].copy().reshape(rows,cols,-1)
        return subdivide(subdivide(a).transpose(1,0,2)).transpose(1,0,2)
    points = patch('POSITION')
    col = patch('COLOR_0').clip(0,1)
    x,y,z = np.moveaxis(points,-1,0)
    y += .0024*np.sin(67*x+12*np.sin(z*5)) * np.sin(28*z+15*x) + .0013*np.sin(112*z-44*x)
    uv = patch('TEXCOORD_0')
    # The field uses a different parameterisation from the hem in the export.
    def rim(a):
        return np.vstack((a[0,:-1],a[:-1,-1],a[-1,:0:-1],a[:0:-1,0]))
    def close(a):
        return np.vstack((a,a[:1]))
    grid(m,points.transpose(1,0,2),uv.transpose(1,0,2))
    colors = col.transpose(1,0,2).reshape(-1,3).tolist()
    edge = rim(points)
    skirt = close(edge)
    grid(m,np.stack((skirt,skirt-(0,.012,0))))
    colors.extend(close(rim(col)).tolist())
    colors.extend((close(rim(col))*.75).tolist())
    cord(m, edge, .0027, f.Y)
    if index==3:
        # Loose wool tufts gathered in small groups along the folded throw.
        for i,pt in enumerate(points[0,1:-1:2]):
            end = pt+(.003*sin(i),-.018+.005*sin(4*i),-.03+.004*cos(i))
            c.tube(m,pt,end,.0029,.0015,6)
    colors.extend(([.52,.38,.215] if index==3 else [.62,.58,.49],)*(len(f.batches[f.node,m][0])-len(colors)))
    replace_mesh(c,index,colors)


def originals(c):
    # Refit imported studio meshes once. The other models are rebuilt directly
    # from their dimensions in cottage.py.
    for name in ('house/shell','furniture/desk','furniture/bed','furniture/rug',
                 'props/pillow-bed','house/hall','house/door','house/windows'):
        doc = c.raw(name)
        extras = doc['asset'].setdefault('extras',{})
        if extras.get('interior'):
            continue
        extras['interior'] = True
        f.node = 'Finish'
        if name=='house/shell':
            timber(c)
        if name=='furniture/desk':
            desk(c)
        if name=='furniture/bed':
            quilt(c,2,40,43)
            quilt(c,3,20,41)
        if name=='furniture/rug':
            m=c.prim(0)['material']
            v=c.vertices(0).copy()
            box(m,(v.min(0)+v.max(0))/2,np.ptp(v,axis=0),np.eye(3),.009,5)
            x,y,z=np.array(f.batches[f.node,m][0]).T
            f.texcoords[f.node,m]=np.stack((x/.408,z/.408),-1).tolist()
            replace_mesh(c,0)
        if name=='props/pillow-bed':
            m = c.prim(0)['material']
            doc['materials'][m]['pbrMetallicRoughness']['baseColorFactor']=[.86,.823,.732,1]
            cushion(m,m,(-3.08,.5945,4.789),(.638,.136,.412),0,True)
            f.texcoords[f.node,m] = (np.array(f.texcoords[f.node,m])/.385).tolist()
            replace_mesh(c,0)
        finishes()
        f.save(name)


if __name__ == '__main__':
    import cottage as c
    swatches()
    c.room_door('bedroom-door',1.116)
    c.room_door('bath-door',.918)
    c.interior()
    c.wardrobe()
    c.work(write_atlas=False)
    c.bath()
    c.kitchen()
    originals(c)
    print(c.stats)
