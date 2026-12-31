"""Bake the beach props against lake.py's sand profile. Run after lake.py."""
from collections import defaultdict
from math import cos, sin, radians, tau
import json

import numpy as np
from PIL import Image
from lake import c, f, mesh, place, terrain, trail, put

# Physical dimensions in metres. The prefix selects the glTF surface, followed
# by the tint at each vertex. Keep one draw per finish, including the fittings.
oak, teak, dark = 'wffedcc', 'we0b397', 'w94634c'
cream, iron, brass = 'pf4e5be', 'm4a4b43', 'mc18e55'
blue, orange, teal = 'v154655', 'vdf652b', 'v3d9693'
rubber, cord = 'r222929', 'cdbba8a'
items = []
groups = defaultdict(list)
rng = np.random.default_rng(413)
finishes = {
    # name, metallic, roughness, base color texture, normal map
    'w': ('Oiled timber', 0, .91, 'oak_veneer_01_diff_1k.jpg', 'oak_veneer_01_nor_gl_1k.jpg'),
    'p': ('Weathered enamel', 0, .58, 'beach-paint.jpg', 'oak_veneer_01_nor_gl_1k.jpg'),
    'm': ('Aged hardware', .78, .35, None, None),
    'v': ('Marine vinyl', 0, .41, None, None),
    'r': ('Rubber', 0, .78, None, None),
    'c': ('Canvas', 0, .89, None, 'fabric_pattern_05_nor_gl_1k.jpg'),
    's': ('Ticking', 0, .86, 'beach-ticking.jpg', 'fabric_pattern_05_nor_gl_1k.jpg'),
    'e': ('EVA deck pad', 0, .82, 'beach-grip.jpg', 'beach-grip-normal.jpg'),
}


def textiles_and_paint():
    root = c.root/'textures'
    random = np.random.default_rng(734)
    # The unpainted flecks follow the actual pores in the shared normal map.
    oak_map = np.asarray(Image.open(root/'oak_veneer_01_diff_1k.jpg'), float).mean(axis=2)
    weather = np.clip((119-oak_map)*.9, 0, 60)
    specks = random.normal(0, 3, oak_map.shape)
    field = 241+.44*(oak_map-oak_map.mean())-weather+specks
    def write(name, values):
        Image.fromarray(np.uint8(np.clip(values, 0, 255))).convert('RGB').save(
            root/('beach-'+name+'.jpg'), quality=93, subsampling=0)
    write('paint', field)
    y, x = np.indices((512, 512))
    u = abs(x%128-64)
    stripe = np.where(((u < 25) | ((u > 30) & (u < 35)))[..., None],
                      [30, 75, 88], [220, 207, 176])
    weave = random.normal(0, 6, x.shape)+6*((x+y) % 2)-3
    write('ticking', stripe+weave[..., None])
    # Rounded diamond cuts in the EVA pad, 18 mm pitch.
    groove = np.minimum(abs((x+y)%32-16), abs((x-y)%32-16))
    h = np.clip(groove/5, 0, 1)
    write('grip', 153+91*h+weave)
    dy, dx = np.gradient(h)
    write('grip-normal', np.stack((128-290*dx, 128+290*dy, 251-85*(1-h)), axis=-1))


def material(key):
    name, metal, rough, diffuse, normal = finishes[key]
    i = c.mat(name, 'ffffff', metal, rough, diffuse)
    record = f.doc['materials'][i]
    def texture(path):
        image = put('images', dict(uri='../textures/'+path))
        return dict(index=put('textures', dict(source=image)))
    if normal:
        record['normalTexture'] = texture(normal)
    if key == 'w':
        arm = texture('oak_veneer_01_arm_1k.jpg')
        record['pbrMetallicRoughness']['metallicRoughnessTexture'] = arm
        record['occlusionTexture'] = arm
    return i


def unit(a):
    return a / np.linalg.norm(a, axis=-1, keepdims=True).clip(min=1e-12)


def surface(tint, points, *, flip=False, closed=False, uv=None, ao=1., normal=None):
    """Loft sections. U travels around each section, V follows the grain."""
    p = np.asarray(points, float)
    rows, cols, _ = p.shape
    if normal is None:
        along, across = np.gradient(p, axis=(0, 1))
        if closed:
            across[:, 0] = across[:, -1] = p[:, 1]-p[:, -2]
        normal = unit(np.cross(across, along))
        if closed:
            for i,j in [(0,1),(-1,-2)]:
                if np.all(p[i]==p[i,0]):
                    normal[i] = unit(normal[j,:-1].mean(0))
        if flip:
            normal *= -1
    if uv is None:
        # Accumulate true arc length, including on curved planks and rope.
        def lengths(axis):
            steps = np.linalg.norm(np.diff(p, axis=axis), axis=-1)
            return np.cumsum(np.insert(steps, 0, 0., axis=axis), axis=axis)
        uv = np.stack((lengths(1), lengths(0)), axis=-1)
        uv *= 3.2 if tint[0] == 'c' else 1.15
        uv += rng.random(2)
    rgb = (np.array(list(bytes.fromhex(tint[1:]))) / 255.)**2.2
    colors = np.broadcast_to(np.asarray(ao)[..., None] * rgb, p.shape)
    a = np.arange(rows*cols).reshape(rows, cols)[:-1, :-1]
    faces = a[..., None] + [0, 1, cols+1, 0, cols+1, cols]
    if flip:
        faces = faces[..., ::-1]
    groups[tint[0]].append((p.reshape(-1, 3), normal.reshape(-1, 3),
                            uv.reshape(-1, 2), colors.reshape(-1, 3), faces.ravel()))


def plank(tint, center, size, radius=.005, tilt=0, yaw=0, cloth=False):
    """Fillet every edge of a timber or upholstered panel, including end grain."""
    half = np.array(size)*.5
    inner = half-min(radius, .92*half.min())
    radius = half[0]-inner[0]
    rotation = np.array([c.rot(axis, yaw=yaw, tilt=tilt) for axis in np.eye(3)])
    offset = rng.random(2)
    for axis in range(3):
        others = [i for i in range(3) if i != axis]
        u, v = sorted(others, key=lambda a: half[a])
        def samples(k):
            edge = inner[k]+radius*np.linspace(0, 1, 5 if cloth else 3)
            centerline = np.linspace(-inner[k], inner[k], 33 if cloth else 2)[1:-1]
            return np.r_[-edge[::-1], centerline, edge]
        x, y = np.meshgrid(samples(u), samples(v))
        for sign in (-1, 1):
            p = np.empty(x.shape+(3,))
            p[..., u], p[..., v], p[..., axis] = x, y, sign*half[axis]
            core = np.clip(p, -inner, inner)
            n = unit(p-core)
            p = core+n*radius
            if cloth:
                # A shallow crown, with gathering at the sewn corners.
                tx, ty, tz = np.moveaxis(p/half, -1, 0)
                p[..., 1] += ty*(.009*(1-tx**2)*(1-tz**2)
                                  +.0017*np.sin(47*tx+17*tz)*abs(tz)**6
                                  +.0013*np.sin(41*tz-12*tx)*abs(tx)**6)
                uv = np.stack((p[..., 0]+.172, p[..., 2]), axis=-1)/.344
                if axis == 1:
                    dv,du = np.gradient(p,axis=(0,1))
                    n = unit(np.cross(dv,du))*sign
                if axis == 0:
                    uv[..., 0] += .4*p[..., 1]
                if axis == 2:
                    uv[..., 1] += .4*p[..., 1]
            else:
                uv = np.stack((p[..., u], p[..., v]), axis=-1)*1.23+offset
            flip = (v-u)%3 != sign%3
            surface(tint, p @ rotation+center, uv=uv, flip=flip, normal=n @ rotation,
                    ao=.85+.15*n[..., 1])


def frame(points):
    t = unit(np.gradient(points, axis=0))
    ref = np.eye(3)[np.argmin(np.max(abs(t), axis=0))]
    a = unit(np.cross(ref, t))
    return t, a, np.cross(t, a)


def pipe(tint, points, radius, n=14, cap=True):
    points = np.asarray(points, float)
    t, a, b = frame(points)
    angle = np.linspace(0, tau, n+1)[None, :, None]
    radial = a[:, None]*np.cos(angle)+b[:, None]*np.sin(angle)
    p = points[:, None]+radial*np.asarray(radius)[..., None, None]
    surface(tint, p, closed=True)
    if cap:
        for i in (0, -1):
            end = np.array((p[i], np.broadcast_to(points[i], p[i].shape)))
            outward = t[i] if i else -t[i]
            surface(tint, end, normal=np.broadcast_to(outward, end.shape), flip=i==0)


def bolt(at, direction, radius=.007):
    at, d = np.asarray(at), np.asarray(direction)*radius
    pipe(brass, [at-.22*d, at+.14*d, at+.31*d], [radius, radius, .78*radius], n=10)


def spline(rows, samples=8):
    # Cubic Hermite interpolation in station order. Also works on vertical ends.
    p = np.array(rows, float)
    m = np.gradient(p, axis=0)
    u = np.arange(samples)[None, :, None]/samples
    curve = ((1-u)**2*((1+2*u)*p[:-1, None]+m[:-1, None]*u)
             +u**2*((3-2*u)*p[1:, None]+m[1:, None]*(u-1)))
    return np.vstack((curve.reshape(-1, p.shape[1]), p[-1]))


def item(name, model, at, yaw, size, parent=None, surface=False, kg=0):
    body = dict(mode='carry' if kg else 'fixed', size=size, surface=surface, kg=kg)
    items.append(dict(id=name, model=model, at=[round(float(t), 4) for t in at],
                      yaw=yaw, body=body, parent=parent))


def ground(x, d):
    return terrain(x, d, trail(x, d))


def bake(name, x, d, yaw, size, shape, slope=False, surface=False, upright=False):
    c.begin()
    a = radians(yaw)
    def sand(u, z):
        return ground(x+u*cos(a)+z*sin(a), d+u*sin(a)-z*cos(a))
    y = sand(0, 0)
    # A rigid boat rests on its stern and floats at the bow. Soft inflatables
    # follow the local slope, including the small crossfall near the rocks.
    boat = name.startswith('skiff')
    if boat:
        y = sand(0, -1.87)-.258
    shape(lambda u, z: sand(u, z)-y)
    total = 0
    for key, parts in groups.items():
        vert, normals, uv, colors, faces = zip(*parts)
        offsets = np.cumsum([0]+[len(v) for v in vert[:-1]])
        index = np.concatenate([idx+off for idx, off in zip(faces, offsets)])
        p, normals, uv, colors = map(np.concatenate, (vert, normals, uv, colors))
        if upright:
            # Turn the deck towards the path, leaving 20 cm of the tail in the sand.
            p[:, 1], p[:, 2] = p[:, 2].copy()+1.38, .08-p[:, 1].copy()
            normals[:, 1], normals[:, 2] = normals[:, 2].copy(), -normals[:, 1].copy()
        elif boat or slope:
            if boat:
                # Bake contact falloff under thwarts, in the bilge and at the waterline.
                _, h, z = p.T
                shade = np.clip((.35-h)*8,0,1)
                seats = sum(np.exp(-((z-center)/.18)**4) for center in (-1.35,-.12,.99))
                colors *= (1-.38*shade*seats-.24*np.clip((.145-h)/.10,0,1))[:,None]
                dx, dz = 0., -.113
                # Rocker raises the keel at the stem without flooding the footwell.
                p[:, 1] += dz*p[:, 2]+.115*np.maximum(0,p[:,2]-.65)**2
                dz = dz+.23*np.maximum(0,p[:,2]-.65)
            else:
                u, z = p[:, 0], p[:, 2]
                dx = (sand(u+.03,z)-sand(u-.03,z))/.06
                dz = (sand(u,z+.03)-sand(u,z-.03))/.06
                p[:, 1] += sand(u,z)-y-.017
            normals[:, 0] -= normals[:, 1]*dx
            normals[:, 2] -= normals[:, 1]*dz
            normals /= np.linalg.norm(normals, axis=1)[:,None]
        assert np.isfinite(p).all() and np.isfinite(normals).all() and len(uv)==len(p)
        # Trim the collapsed triangles at fan poles before tangent generation.
        pa, pb, pd = p[index.reshape(-1, 3)].transpose(1, 0, 2)
        face = np.cross(pb-pa, pd-pa)
        keep = np.linalg.norm(face, axis=1) > 1e-10
        index = index.reshape(-1, 3)[keep].ravel()
        assert ((face[keep]*normals[index.reshape(-1,3)].mean(1)).sum(1)>0).all()
        assert np.allclose(np.linalg.norm(normals, axis=1), 1.) and np.isfinite(uv).all()
        assert colors.min() >= 0 and colors.max() <= 1
        place(mesh(finishes[key][0], material(key), index, POSITION=p, NORMAL=normals,
                   TEXCOORD_0=uv, COLOR_0=colors))
        total += len(index)//3
    groups.clear()
    f.save('nature/'+name)
    item(name, 'nature/'+name, [x, y, -d], yaw, size, surface=surface)
    print(name, total, 'triangles,', len(f.doc['nodes']), 'draws, at', items[-1]['at'])
    return y



def oar(x, y, angle, accent, paddle=False):
    """Turned shaft, sleeved collar, palm grip and a spoon with a solid edge."""
    def at(z, u=0., v=0.):
        if paddle:
            v = v+.014*(z+1)
        return (x+sin(angle)*z+cos(angle)*u, y+v, cos(angle)*z-sin(angle)*u-(.354 if paddle else 0))
    def ring(tint, rows, n=20):
        pipe(tint, [at(z) for z, _ in rows], [r for _, r in rows], n=n)
    if paddle:
        ring(rubber, [(-.98,.014),(.58,.0155)])
        pipe(rubber, [at(-.983,u) for u in (-.062,-.058,-.044,-.016,0,.016,.044,.058,.062)],
             [.007,.014,.017,.016,.016,.016,.017,.014,.007], n=20)
        ring(iron, [(-.975,.018),(-.935,.016),(-.922,.014)])
        ring(iron, [(-.362,.016),(-.359,.019),(-.311,.019),(-.309,.016)])
        for z in (-.355,-.316):
            ring(accent, [(z,.0193),(z+.003,.0193)])
        rows = [(.505,.0155,.0155,0),(.576,.029,.015,-.001),
                (.714,.08,.011,-.004),(.838,.096,.008,-.006),
                (.926,.091,.006,-.003),(.967,.049,.004,0),(.974,.001,.003,.001)]
    else:
        ring(oak, [(-1.013,.009),(-1.007,.019),(-.99,.021),(-.975,.02),
                   (-.94,.016),(-.89,.016),(-.853,.018),(-.82,.022),
                   (-.32,.022),(.17,.019),(.53,.018)])
        ring(teak, [(-.824,.0225),(-.764,.0226)])
        ring('w875e47', [(-.28,.022),(-.273,.0245),(-.092,.0245),(-.083,.022)])
        for z in (-.27,-.264,-.097):
            ring(cord, [(z,.025),(z+.003,.025)])
        ring(brass, [(-.092,.025),(-.089,.031),(-.082,.031),(-.079,.023)])
        rows = [(.50,.018,.018,0),(.56,.024,.016,0),(.699,.055,.013,-.003),
                (.85,.065,.01,-.007),(.947,.069,.008,-.008),
                (1.002,.066,.007,-.007),(1.034,.044,.005,-.004),(1.043,.001,.003,-.003)]
    z, w, h, bend = spline(rows, 8).T[..., None]
    a = np.linspace(0, tau, 33)
    u = np.cos(a)
    v = h*np.sin(a)*(1-.48*abs(u))+bend+.011*u*u*np.clip((z-.55)*4,0,1)*np.minimum(1,w/.064)
    blade = np.stack(at(z, w*u, v), axis=-1)
    bands = [(0, 33, accent), (32, 35, cream), (34, None, iron)] if paddle else [
        (0, 29, teak), (28, 31, accent), (30, 34, oak), (33, 36, cream), (35, None, accent)]
    for start, end, tint in bands:
        surface(tint, blade[start:end], closed=True)
    cap = np.stack((blade[-1],np.broadcast_to(blade[-1,:-1].mean(0),blade[-1].shape)))
    surface(bands[-1][2],cap,normal=np.broadcast_to((sin(angle),0,cos(angle)),cap.shape))


def painter(x, y, z, hand):
    # A loose coil of three-strand line, with the bare end lying across the turns.
    t = np.linspace(0, 4.65*tau, 560)
    r = .078+.017*t/tau+.003*np.sin(1.7*t)
    coil = np.stack((x+hand*r*np.cos(t), y+.008+.0015*np.sin(t),
                     z+1.18*r*np.sin(t)), axis=1)
    end = spline([coil[-1], (x-.035*hand,y+.021,z-.188), (x+.014*hand,y+.026,z-.135),
                  (x+.11*hand,y+.025,z-.069), (x+.166*hand,y+.013,z-.039),
                  (x+.189*hand,y+.008,z+.056)], 11)
    line = np.vstack((coil[:-1],end))
    _, a, b = frame(line)
    length = np.r_[0,np.cumsum(np.linalg.norm(np.diff(line,axis=0),axis=1))]
    for j in range(3):
        angle = tau*(length[:, None]/.058+j/3)
        path = line+.0036*(a*np.cos(angle)+b*np.sin(angle))
        pipe(cord if j else 'cba9a6c', path, .00425, n=7)
    pipe('c664634', line[-4:], .0082)


def skiff(paint):
    red = paint == 'a73b2b'
    body = 'p'+paint
    trim = 'p243b46' if red else 'p27403d'
    rim = teak if red else oak
    # Sections from transom to stem. Beam and sheer interpolate smoothly.
    zs, rs, hs = spline([(-1.87,.39,.52),(-1.52,.51,.49),(-1.02,.61,.466),
                         (-.42,.651,.453),(.22,.655,.46),(.81,.59,.488),
                         (1.29,.43,.534),(1.64,.225,.609),(1.92,.025,.707)], 16).T
    def station(z):
        return np.interp(z,zs,rs), np.interp(z,zs,hs)
    def beam(r, q):
        return r*(.53+.47*(1-(1-q)**1.85))
    def sidewall(z, q, inset=0):
        r,h = station(z)
        return np.stack(np.broadcast_arrays(sign*(beam(r,q)-inset), q*h, z), axis=-1)
    # A planed lap on the outside of every strake, and shadow in the rebate.
    strips = (trim, trim, body, body, body, body, cream, body)
    for sign in (-1,1):
        for j,tint in enumerate(strips):
            q = (j+np.array((0,.042,.087,.38,.72,.95,1)))/8
            inset = np.array((0,-.007,-.008,-.006,-.003,-.001,0))
            coat = np.array((.46,.65,.92,1.,1.,.98,.79))
            if j < 2:
                coat *= .73
            surface(tint, sidewall(zs[:,None], q, inset), flip=sign<0, ao=coat)
            # Contrast the painted liner with oiled frames on the red skiff.
            inside = 'pdaceaa' if red else ('wcfad90' if j%2 else 'wddb691')
            inset = .031+np.array((-.003,0,0,0,0,0,-.003))
            surface(inside, sidewall(zs[:-3,None], q, inset), flip=sign>0,
                    ao=coat*(.52+.42*q))
        # Scrapes across the laps are slivers of the underlying primer.
        for _ in range(23):
            center = rng.uniform(-1.68,1.56)
            j = rng.integers(1,8)
            start = rng.uniform(.14,.75)
            line = np.linspace(0,1,7)[:,None]
            z = center+line*rng.uniform(.028,.155)
            thickness = rng.uniform(.01,.048)*np.sin(.02+line*3.1)
            offset = start+.074*line+rng.uniform(-.014,.014,line.shape)
            q = offset+thickness*np.array((-1.,1.))
            depth = np.interp(q,[.087,.38,.72,.95],[-.008,-.006,-.003,-.001])-.00065
            surface('wcbab8e',sidewall(z,(j+q)/8,depth),flip=sign<0)
        # Cap, rubbing strake, inwale and the open spaces between oak blocks.
        for mat,dx,dy,rad in [(rim,-.004,.003,.022),(dark,.006,-.021,.009),
                              (teak,-.068,-.006,.014)]:
            stop = -4 if dx<-.04 else None
            path = np.stack((sign*(rs+dx),hs+dy,zs),axis=-1)[:stop]
            pipe(mat,path,rad)
        pipe(cream,sidewall(zs,.713,-.006),.003)
        for z in np.arange(-1.715, 1.48, .212):
            r,h = station(z)
            plank(rim, (sign*(r-.04),h-.009,z),(.066,.03,.064),.004)
        # Bronze fastenings mark the position of each steam-bent frame.
        for z in np.arange(-1.72, 1.42, .265):
            q = np.linspace(.075,.984,26)
            rib = sidewall(z,q,.034)
            pipe(rim,rib,.016,n=12)
            for k in (2,4,6,7):
                fastener = sidewall(z,(k+.23)/8,-.0065)
                bolt(fastener,(sign,0,0),.0044)
            r,h = station(z)
            bolt((sign*(r-.004),h+.024,z),(0,1,0),.005)
        # A continuous rail supports the thwarts on each side.
        support = np.linspace(-1.77,1.27,65)
        pipe(dark,sidewall(support,.311/station(support)[1],.047),.02)
    # Keel, bilge and sole boards. The more exposed ends of the boards are dark.
    def bottom(y, b, tint, up):
        surface(tint, np.stack(np.broadcast_arrays(rs[:,None]*np.array((-b,b)), y,
                                                     zs[:,None]), axis=-1), flip=up)
    bottom(0,.53,trim,False)
    bottom(.045,.55,dark,True)
    pipe(dark,[(0,-.003,z) for z in zs],.026)
    for j in range(-3,4):
        length=3.12-.065*j*j
        x=j*.101
        plank((teak if j%2 else 'wc88864') if red else (oak if j%2 else teak),
              (x,.134,-.16),(.095,.027,length))
        for z in (-.884,.384):
            bolt((x,.147,z),(0,1,0),.004)
    # Thick transom boards with lap detail, a reinforced rim and hanging eyes.
    for j,tint in enumerate(strips):
        q = (j+np.array((0,.042,.087,.38,.72,.95,1)))/8
        across = np.linspace(-1,1,21)[:,None]
        for inner in (False,True):
            lap = np.array((0,-.006,-.007,-.005,-.002,-.001,0))
            width = beam(.39,q)-lap
            depth = -1.834 if inner else -1.87+lap
            panel = np.stack(np.broadcast_arrays(width*across,q*.52,depth),axis=-1)
            surface(teak if inner else tint,panel,flip=inner,
                    ao=np.array((.48,.67,.95,1.,1.,.98,.8))*(.84 if inner else 1))
    for sign in (-1,1):
        q = np.linspace(.035,.951,34)
        pipe(dark,np.stack((sign*beam(.39,q),.52*q,-1.868+0*q),axis=1),.012)
    plank(rim,(0,.517,-1.844),(.799,.041,.087),.008)
    for sign in (-1,1):
        plank(dark,(sign*.243,.324,-1.817),(.045,.336,.034))
        for y in (.22,.441):
            bolt((sign*.243,y,-1.878),(0,0,-1),.008)
        plank(brass,(sign*.308,.46,-1.875),(.035,.076,.008),.003)
        for y in (.436,.482):
            bolt((sign*.308,y,-1.879),(0,0,-1),.006)
        plank(teak,(sign*.331,.49,-1.763),(.064,.046,.262),yaw=sign*.86)
    grip = [(-.145,.416,-1.87),(-.129,.419,-1.902),(-.08,.42,-1.906),
            (.08,.42,-1.906),(.129,.419,-1.902),(.145,.416,-1.87)]
    pipe(brass,spline(grip,5),.008)
    for x in (-.145,.145):
        plank(brass,(x,.416,-1.874),(.032,.068,.011))
        for y in (.393,.439):
            bolt((x,y,-1.88),(0,0,-1),.0045)
    # Curved bow planking under a bronze cleat, scarfed stem and keel shoe.
    # Scribe each foredeck plank to the inside of the curved cap rail.
    for j in range(-6,7):
        x0 = j*.065
        u = np.array((-.031,-.031,-.029,-.026,.026,.029,.031,.031,-.031))
        height = np.array((-.014,.002,.005,.006,.006,.005,.002,-.014,-.014))
        x = x0+u
        end = np.interp(abs(x)+.013,rs[zs>1][::-1],zs[zs>1][::-1])
        z = 1.245+np.linspace(0,1,25)[:,None]*(end-1.245)
        y = station(z)[1]+height+.003*(1-(x/.45)**2)
        deck = np.stack(np.broadcast_arrays(x,y,z),axis=-1)
        surface(rim if j%3 else teak,deck,closed=True,flip=True,
                ao=np.array((.45,.64,.92,1.,1.,.92,.64,.45,.45)))
        bolt((x0,station(1.29)[1]+.008,1.29),(0,1,0),.004)
    plank(dark,(0,.51,1.25),(.854,.036,.036),.005)
    pipe(dark,[(0,h,1.914) for h in np.linspace(.008,.688,25)],.033)
    pipe(brass,[(0,h,1.944) for h in np.linspace(.063,.678,15)],.005)
    plank(brass,(0,.578,1.48),(.137,.014,.049),tilt=-.2)
    for sign in (-1,1):
        pipe(brass,[(sign*.033,.574,1.48),(sign*.026,.622,1.48)],[.016,.011])
        bolt((sign*.055,.584,1.48),(0,1,0),.005)
    pipe(brass,spline([(-.106,.624,1.48),(-.064,.619,1.48),(0,.62,1.48),
                       (.064,.619,1.48),(.106,.624,1.48)]),.011)
    for z in (-1.35,-.12,.99):
        r,h = station(z)
        half = beam(r,.36/h)-.054
        for offset in (-.069,.069):
            plank(oak if red else teak,(0,.36,z+offset),(2*half,.042,.132))
            for sign in (-1,1):
                bolt((sign*(half-.045),.381,z+offset),(0,1,0),.006)
        for sign in (-1,1):
            plank(dark,(sign*(half-.043),.25,z),(.047,.183,.199))
            plank(teak,(sign*(half-.047),.324,z),(.092,.033,.304))
    for sign in (-1,1):
        x=sign*.624
        plank(brass,(x,.471,.16),(.066,.012,.12))
        for z in (.118,.202):
            bolt((x,.478,z),(0,1,0),.006)
        pipe(brass,[(x,.47,.16),(x,.497,.16),(x,.506,.16)],[.021,.019,.011])
        theta=np.linspace(-2.01,2.01,33)
        fork=[(x,.548-.046*cos(t),.16+.046*sin(t)) for t in theta]
        pipe(brass,fork,.008)
        for tip in (fork[0],fork[-1]):
            pipe(brass,[np.asarray(tip)+(0,t,0) for t in (-.005,.001,.007)],[.009,.011,.007])
    painter(-.032,.148,-.627 if red else .451,1 if red else -1)
    oar(-.15,.404,.115 if red else -.081,trim)
    oar(.152,.404,3.04 if red else 3.264,body)



def sup(_):
    # The rail is one continuous seam from the square tail around the nose.
    side = [(0,-1.58),(.17,-1.574),(.272,-1.527),(.335,-1.397),
            (.381,-1.096),(.405,-.595),(.41,-.09),(.397,.355),(.366,.745),
            (.327,.97),(.254,1.249),(.176,1.43),(.077,1.551),(0,1.58)]
    x,z = spline(side+[(-x,z) for x,z in side[-2::-1]],10).T
    dx,dz = np.gradient(x),np.gradient(z)
    nx,nz = unit(np.stack((dz,-dx),axis=1)).T
    nz[[0,-1]],nx[[0,-1]] = -1.,0.
    def rocker(z):
        return .17*np.maximum(z-.9,0)**2+.03*np.maximum(-1.-z,0)**2
    def rail(rows):
        sections=[]
        for inset, height in rows:
            zz = z-inset*nz
            sections.append(np.stack((x-inset*nx,height+rocker(zz),zz),axis=1))
        return np.stack(sections,axis=1)
    profile = [(.052,.139),(.046,.138),(.042,.137),(.033,.134),(.025,.129),
               (.017,.122),(.009,.112),(.004,.099),(.001,.09),(0,.075),
               (0,.056),(.002,.047),(.005,.041),(.009,.032),(.018,.019),
               (.026,.011),(.038,.004),(.048,.001),(.052,0)]
    shell = rail(profile)
    for begin, end, tint in [(0,2,'vddd5bd'),(2,7,orange),(7,8,'vf3dfb2'),
                             (8,12,teal),(12,14,'vda6c39'),(14,18,blue)]:
        surface(tint,shell[:,begin:end+1],flip=True)
    for i, tint in [(0,'vddd5bd'),(-1,blue)]:
        face = shell[:,i,None,:]*np.linspace(0,1,31)[None,:,None]
        face[:,:,1] = rocker(face[:,:,2])+profile[i][1]
        dz = .34*np.maximum(face[:,:,2]-.9,0)-.06*np.maximum(-1-face[:,:,2],0)
        normal = unit(np.stack((dz*0,dz*0+1,-dz),axis=-1))
        surface(tint,face,flip=i==0,normal=normal if i==0 else -normal)
    # Trapezoidal pad panels with a narrow reveal at every heat-sealed joint.
    widths = [(-1.39,.222),(-1.31,.272),(-.95,.307),(-.24,.326),
              (.13,.327),(.43,.308),(.517,.275)]
    levels = [-1.39,-1.225,-1.155,-.538,-.43,-.37,.265,.334,.517]
    for j,(a,b) in enumerate(zip(levels,levels[1:])):
        z = np.linspace(a+.004,b-.004,12)[:,None]
        w = np.interp(z,*zip(*widths))
        for sign in (-1,1):
            u = np.linspace(0,1,13)
            xx = sign*(.005+u*w)
            zz = z+.045*u*np.clip((z+1.39)*5,0,1)
            y = .149+rocker(zz)
            pad = np.stack((xx,y,zz),axis=-1)
            tint = ('e246368','ed96931','e243f4e','e387c7b','edf7332',
                    'e243f4e','e316964','e244452')[j]
            surface(tint,pad,flip=sign>0,uv=pad[:,:,(0,2)]/.304)
            for edge in (pad[:,0],pad[:,-1],pad[0],pad[-1]):
                side = np.stack((edge,edge-(0,.011,0)),axis=1)
                surface(blue,side)
    # Welded patches, stainless half-rings and crossed luggage elastic.
    stainless = 'mb6b5a7'
    for sign in (-1,1):
        for j,(z,x) in enumerate([(.68,.238),(.92,.211),(1.159,.162)]):
            y=.142+rocker(z)
            x*=sign
            pipe(blue,[(x,y-.007,z),(x,y+.002,z),(x,y+.005,z)],[.044,.042,.032],n=24)
            points=[(x-sign*.023*cos(t),y+.009+.004*cos(t),z+.023*sin(t))
                    for t in np.linspace(-tau/4,tau/4,18)]
            pipe(stainless,points,.0027,n=8)
            plank(rubber,(x,y+.009,z),(.028,.009,.048),radius=.004)
            if j<2:
                target = (-sign*(.211 if j==0 else .162)+sign*.022,.154,z+.24)
                path = np.linspace((x-sign*.022,.154,z),target,16)
                path[:,1] += rocker(path[:,2])+.004*sign*np.sin(np.linspace(0,tau/2,16))
                pipe(rubber,path,.0048,n=10)
        pipe(rubber,[(sign*x,.157+rocker(z),z) for x,z in
                     [(.216,.68),(.189,.92),(.14,1.159)]],.0042)
    # Raised webbing grip and recessed inflation valve.
    for z in (-.185,.012):
        plank(blue,(0,.15,z),(.081,.015,.066))
    pipe(rubber,spline([(0,.152,-.19),(0,.185,-.15),(0,.193,-.089),
                        (0,.185,-.026),(0,.152,.012)]),.013)
    pipe('c2a3337',[(0,.191,-.145),(0,.191,-.03)],.017)
    for y,r,tint in [(.148,.044,blue),(.154,.036,'vcdc6b4'),(.161,.027,rubber),
                     (.165,.022,'v88857b')]:
        pipe(tint,[(0,y-.007,-1.11),(0,y,-1.11)],r,n=28)
    plank(rubber,(0,.166,-1.11),(.035,.008,.009))
    # A swept skeg fairing, a solid tapered foil and the paddle lashed to the pad.
    plank(blue,(0,-.007,-1.03),(.062,.025,.303),radius=.011)
    a = np.linspace(0,tau,31)
    y,pos,length,w = spline([(-.012,-1.032,.121,.011),(-.063,-1.094,.088,.009),
                             (-.158,-1.18,.05,.006),(-.183,-1.21,.029,.004),
                             (-.19,-1.219,.003,.001)], 5).T[...,None]
    surface(rubber,np.stack(np.broadcast_arrays(w*np.sin(a),y,pos+length*np.cos(a)),axis=-1),
            flip=True,closed=True)
    angle = 2.964
    oar(.238,.17,angle,orange,True)
    for z in (.168,-.757):
        u=(z+.354)/cos(angle)
        x=.238+sin(angle)*u
        y=.17+.014*(u+1)
        for side in (-1,1):
            plank(blue,(x+side*.04,.151,z),(.035,.012,.057))
        pipe('c394244',spline([(x-.04,.153,z),(x-.02,y+.008,z),(x,y+.018,z),
                               (x+.02,y+.008,z),(x+.04,.153,z)]),.005)


def cushion(tint, center, size, exponent=.48, tilt=0, tuck=False):
    """Pressurised welded shell, with dimples where the faces are bonded."""
    def power(x):
        return np.sign(x)*np.where(abs(x)<1e-8,0.,abs(x))**exponent
    a = np.linspace(-tau,0,129)
    b = np.linspace(-tau/4,tau/4,43)[:,None]
    x = power(np.cos(b)*np.cos(a))*size[0]/2
    z = power(np.cos(b)*np.sin(a))*size[2]/2
    y = np.broadcast_to(power(np.sin(b))*size[1]/2,x.shape).copy()
    ao = .84+.13*y/(size[1]/2)
    if tuck:
        for xx in (-.245,0,.245):
            r2 = ((x-xx)**2+z**2)
            dimple = np.exp(-r2/.004)+.17*np.exp(-r2/.00029)
            y -= .056*dimple*(b>0)
            ao -= .29*dimple
    rotation = np.array([c.rot(axis,tilt=tilt) for axis in np.eye(3)])
    surface(tint,np.stack((x,y,z),axis=-1)@rotation+center,closed=True,ao=ao,flip=True)


def seam(tint, center, size, radius=.003, tilt=0):
    w,d = size
    path = []
    for i in range(4):
        for a in np.linspace(i*tau/4,(i+1)*tau/4,10):
            x = (w/2-.024)*(1 if i in (0,3) else -1)+.024*cos(a)
            z = (d/2-.024)*(1 if i in (0,1) else -1)+.024*sin(a)
            path.append(f.add(center,c.rot((x,0,z),tilt=tilt)))
    pipe(tint,path+[path[0]],radius,n=9,cap=False)


def mattress(_):
    # Interconnected longitudinal chambers. The dipped welds stay visible in
    # raking light because the inflated shape runs all the way to the end cap.
    cushion('v14505e',(0,.058,0),(.936,.121,1.946),.165)
    seam('v397876',(0,.063,0),(.938,1.945),.004)
    for j in range(-3,4):
        x0 = j*.13
        a = np.linspace(-tau/4,tau/4,29)
        z = np.linspace(-.492,.968,65)[:,None]
        x = x0+.065*np.sin(a)+.0023*np.sin(7*z+j)
        zz = z-.036*np.sin(a)**2*np.clip((z-.895)/.073,0,1)
        pressure = np.sqrt(np.clip(1-(np.maximum(0,(z-.88)/.092))**2,.02,1))
        y = .078+(.035+.066*np.cos(a))*pressure
        y += .0028*np.sin(7*j+5*z)+.0018*np.sin(36*z+4*j)*np.sin(a)**6
        tint = 'v27878a' if abs(j)==3 else 'v50aaa9'
        surface(tint,np.stack((x,y,zz),axis=-1),flip=True,ao=.64+.36*np.cos(a))
        # Close the toe of each chamber with a soft return to the underside.
        line = np.stack((x[-1],y[-1],zz[-1]),axis=-1)
        toe = np.stack((line,line-(0,.018,-.003),line-(0,.058,.017)))
        surface(tint,toe,flip=True,ao=np.array([[.91],[.78],[.66]]))
    cushion('v55afac',(0,.13,-.669),(.906,.198,.589),.46,tuck=True)
    for xx in (-.245,0,.245):
        pipe('v479f9f',[(xx,.156,-.669),(xx,.165,-.669)],.018,n=24)
    x,z=.328,-.657
    for tint,y,r in [('v1c777d',.211,.045),('vede4ce',.223,.031),
                     ('v888c80',.234,.025),('ve2d7bc',.244,.022)]:
        pipe(tint,[(x,y-.023,z),(x,y,z)],[r*1.08,r],n=32)
    plank('vdfdac6',(x,.244,z),(.038,.009,.009))
    pipe('vdbcdaa',spline([(x,.24,z),(x-.027,.243,z+.045),
                           (x-.002,.216,z+.06),(x,.213,z+.028)]),.003, n=8)



def chair(sand):
    # Both upholstered panels turn around the same pivot as their support rails.
    tilt = .55
    def back(x,y,z):
        return f.add((0,.285,-.224), c.rot((x,y,z),tilt=tilt))
    for sign in (-1,1):
        x=.347*sign
        plank(teak,(x,.255,0),(.055,.078,1.94),.007)
        for z in (-.79,.786):
            low=min(.171, sand(x,z)-.06)
            plank(teak,(x,(.254+low)/2,z),(.068,.254-low,.074))
            plank(dark,(x,.20,z),(.072,.019,.079),.003)
            for offset in (-.017,.017):
                bolt((x+sign*.027,.253,z+offset),(sign,0,0),.006)
        plank(oak,back(x,0,-.415),(.047,.063,.844),.006,tilt=tilt)
        pipe(brass,[(x+sign*t,.285,-.224) for t in (0,.029,.033)],[.032,.032,.029],n=24)
        bolt((x+sign*.033,.285,-.224),(sign,0,0),.015)
        # Recessed prop and the toothed brass adjuster.
        x=.296*sign
        plank(dark,(x,.272,-.747),(.041,.032,.381))
        for z in (-.90,-.839,-.778,-.717,-.656):
            plank(brass,(x,.297,z),(.04,.023,.013),.003,tilt=.32)
        pipe(teak,[(x,.292,-.878),back(x,0,-.514)],.021,n=18)
        pipe(brass,[back(x,0,-.514),back(sign*.375,0,-.514)],.015)
    for z in (-.79,.786):
        plank(dark,(0,.211,z),(.688,.054,.047))
    for i in range(10):
        plank(oak,(0,.262,-.187+i*.122),(.68,.038,.108))
    for i in range(7):
        plank(oak,back(0,0,-.074-i*.119),(.68,.04,.109),tilt=tilt)
    def canvas(at,length,angle):
        plank('sffffff',at(0,.067,0),(.662,.092,length),.029,tilt=angle,cloth=True)
        for y in (.044,.09):
            seam('cceb891',at(0,y,0),(.661,length-.001),.0036,tilt=angle)
    canvas(lambda x,y,z:(x,.271+y,.382+z),1.176,0)
    canvas(lambda x,y,z:back(x,y,z-.46),.789,tilt)
    pillow=back(0,.165,-.687)
    cushion('ce3d6b7',pillow,(.558,.112,.253),.44,tilt=tilt)
    # The bands follow the compressed section of the pillow at each edge.
    rotation=np.array([c.rot(axis,tilt=tilt) for axis in np.eye(3)])
    for sign in (-1,1):
        x=np.linspace(.178,.214,9)*sign
        scale=(1-(abs(x)/.279)**(2/.44))**.22
        t=np.linspace(0,tau,75)[:,None]
        y=.058*scale*np.sign(np.cos(t))*abs(np.cos(t))**.44
        z=.129*scale*np.sign(np.sin(t))*abs(np.sin(t))**.44
        path=np.stack(np.broadcast_arrays(x,y,z),axis=-1)@rotation+pillow
        surface('c346366',path,flip=sign>0)
        for edge in (path[:,0],path[:,-1]):
            pipe('cbaab8e',edge,.0014,n=7,cap=False)


def table(sand):
    for i in range(7):
        z=(i-3)*.086
        plank((oak,'weaba94','wfacda0')[i%3],(0,.49,z),(.601,.04,.08),.004)
        for sign in (-1,1):
            bolt((sign*.228,.509,z),(0,1,0),.005)
    for sign in (-1,1):
        x=sign*.228
        plank(teak,(x,.444,0),(.046,.054,.549))
        for z in (-.212,.212):
            y=sand(x,z)-.037
            plank(teak,(x,(.457+y)/2,z),(.047,.457-y,.049))
            plank(dark,(x,.163,z),(.05,.018,.052),.003)
            bolt((x+sign*.023,.434,z),(sign,0,0),.007)
            bolt((x+sign*.023,.106,z),(sign,0,0),.008)
        plank(dark,(0,.108,sign*.212),(.479,.04,.037))
        plank(teak,(0,.423,sign*.212),(.444,.072,.036))
    for i in range(5):
        plank(oak,((i-2)*.08,.14,0),(.073,.026,.477),.0035)


def post(sand):
    low=min(sand(.09,.09),sand(-.09,-.09))-.18
    plank(teak,(0,(low+.76)/2,0),(.174,.76-low,.174),.009)
    for y in (.16,.654):
        plank(iron,(0,y,0),(.187,.055,.187),.007)
        for x,z in [(0,1),(1,0),(0,-1),(-1,0)]:
            axis=np.array([x,0,z])
            p=axis*.093+(0,y,0)
            pipe('m76664c',[p,p+.003*axis],.018,n=20)
            pipe(brass,[p+.003*axis,p+.009*axis,p+.011*axis],[.011,.011,.008],n=6)
    plank(dark,(0,.716,0),(.243,.056,.243),.007)
    plank(oak,(0,.76,0),(.307,.04,.307),.006)
    for x in (-.121,.121):
        for z in (-.121,.121):
            bolt((x,.778,z),(0,1,0),.007)



if __name__ == '__main__':
    textiles_and_paint()
    bake('skiff-pine',-7.52,50.78,-174,[1.34,.58,3.8],lambda _: skiff('1a7778'))
    bake('skiff-red',-5.67,50.98,174,[1.34,.58,3.8],lambda _: skiff('a73b2b'))
    bake('paddleboard',-8.06,47.47,-132,[.94,2.96,.37],sup,upright=True)
    bake('airbed',11.85,49.34,-168,[.94,.20,1.95],mattress,slope=True)
    bake('sunbed',7.63,46.96,-159,[.76,.39,1.98],chair)
    bake('beach-table',8.62,46.60,0,[.60,.51,.60],table,surface=True)
    item('beach-cola','props/zero',[-.08,.51,.045],-55,[.07,.296,.07],parent='beach-table',kg=.57)
    items[-1]['body']['round']=True
    bake('beacon-post',.53,42.55,0,[.29,.78,.29],post,surface=True)
    item('lantern-beach','props/hurricane',[0,.78,0],-12,[.244,.52,.244],parent='beacon-post')
    rows = [json.dumps({k:v for k,v in obj.items() if v is not None}) for obj in items]
    layout = c.root/'beach.json'
    result = '[\n  '+',\n  '.join(rows)+'\n]\n'
    if not layout.exists() or layout.read_text('utf8') != result:
        layout.write_text(result, encoding='utf8')
