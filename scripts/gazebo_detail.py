"""Rebuild pavilion, log rack and barbecue after cottage.py and lake.py.
The shell and seating measurements are shared with garden.rs and world.rs.
Run python scripts/gazebo_detail.py with NumPy and Pillow.
"""
from math import cos, sin, tau

import numpy as np
from PIL import Image

from beach import c, f, groups, mesh, pipe, place, plank, put, spline, surface, unit

rng = np.random.default_rng(10891)
rand = rng.uniform

# Preserve named surfaces in the original GLBs. A single batch also contains
# all colour variations of the same timber, masonry or metal finish.
oak = 'oak_veneer_01'
stone = 'grey_plaster_02'
clay = 'gazebo-clay'
finishes = {
    # Material, roughness, metallic, map pair or None
    'L': ('Weathered larch', .77, 0, oak),
    'S': ('Cedar shakes', .86, 0, oak),
    'Z': ('Dark zinc', .49, .62, None),
    'F': ('Split sandstone', .90, 0, stone),
    'B': ('Woodstore bark', .94, 0, 'pine_bark'),
    'E': ('Cut end grain', .88, 0, 'gazebo-rings'),
    'W': ('Sawn cedar', .74, 0, oak),
    'M': ('Zinc', .51, .67, None),
    'C': ('Charcoal', .89, 0, clay),
    'G': ('Embers', .85, 0, None),
    'A': ('Fire brick', .86, 0, clay),
    'J': ('Joint', .92, 0, stone),
    'T': ('Cut stone', .45, 0, 'gazebo-stone'),
    'R': ('Reclaimed brick', .91, 0, clay),
    **{str(i): ('Paving '+str(i), .89, 0, stone) for i in range(4)},
    'U': ('Walnut', .76, 0, oak),
    'I': ('Powder graphite', .46, .56, None),
    'H': ('Brushed steel', .33, .77, None),
    'D': ('Smoked brisket', .51, 0, clay),
    'O': ('Oiled elm', .52, 0, oak),
}


def textures():
    """Metric grain for an individual log, clay pores and a honed worktop."""
    state = np.random.default_rng(336)
    y,x = np.indices((1024,1024))/512-1
    def field(n):
        low = Image.fromarray(state.normal(size=(n,n)).astype('f'))
        return np.asarray(low.resize(x.shape, Image.Resampling.BICUBIC))
    def write(stem, albedo, relief):
        dy,dx = np.gradient(relief)
        normal = unit(np.stack((-dx,dy,np.ones_like(x)),axis=-1))
        for name, pixels in [('diff',albedo), ('nor_gl',127.5*(1+normal))]:
            path = f.ROOT/'textures'/('gazebo-'+stem+'_'+name+'_1k.jpg')
            Image.fromarray(np.uint8(np.clip(pixels,0,255))).convert('RGB').save(
                path, quality=91, subsampling=0)
    angle = np.arctan2(y,x)
    r = np.hypot(x,y)*(1+.05*np.sin(3*angle)+.018*np.sin(7*angle))
    ring = 23*r+.45*np.sin(19*r)+.32*field(9)+.023*field(77)
    latewood = np.exp(-(.5-ring%1)**2/.011)
    saw = np.sin(321*y+2*x)+.7*np.sin(451*y)
    cut = 187+14*np.sin(15*r)+7*field(24)+6*field(1024)-51*latewood+4*saw
    write('rings',cut[...,None]*[1.16,.95,.73],.27*latewood+.042*saw+.056*field(1024))
    pores = field(733)
    grit = field(211)
    pits = np.clip(-1.25-grit,0,2)+np.clip(-1.63-pores,0,2)
    raw = 218+13*field(8)+8*field(47)+9*grit+11*pores-41*pits
    write('clay',raw,.13*pores+.33*grit-.71*pits+.61*field(55))
    quartz = field(398)
    veins = np.exp(-((y+.47*x+.11*field(7)+.035*field(24))**2)/.0012)
    base = 175+9*field(9)+11*field(55)+26*quartz+20*pores+34*veins
    write('stone',base[...,None]*[1.03,1.,.945],.08*quartz+.04*pores+.1*veins)


def save(name, labels):
    c.begin()
    if name == 'house/woodpile':
        f.doc['asset']['extras'] = {'canopy':True}
    assert groups.keys()==labels.keys()
    total = 0
    maps = {}
    def texture(path):
        if path not in maps:
            image = put('images',dict(uri='../textures/'+path))
            maps[path] = dict(index=put('textures',dict(source=image)))
        return maps[path]
    for key, node in labels.items():
        title, rough, metal, tex = finishes[key]
        i = c.mat(title,'ffffff',metal,rough)
        mat = f.doc['materials'][i]
        if tex:
            mat['pbrMetallicRoughness']['baseColorTexture'] = texture(tex+'_diff_1k.jpg')
            mat['normalTexture'] = texture(tex+'_nor_gl_1k.jpg')
        if key=='G':
            mat['emissiveFactor'] = [.68,.083,.012]
        points, normals, coords, colors, index = zip(*groups[key])
        offsets = np.cumsum([0]+[len(v) for v in points[:-1]])
        index = np.concatenate([ids+off for ids,off in zip(index,offsets)]).reshape(-1,3)
        p,n,uv,rgb = map(np.concatenate,(points,normals,coords,colors))
        if name=='nature/pavilion':
            # This forest module uses world coordinates, unlike the two fixtures.
            rot = np.array([c.rot(axis,yaw=-.56) for axis in np.eye(3)])
            p,n = p@rot+(6.7,0,-13.42), n@rot
        if name=='house/cook':
            x,y,z = p.T
            # Deposits accumulate under the arch, including on the rear lining.
            if key in 'ARJ':
                soot = np.exp(-((x-3.17)/.582)**4-((y-1.153)/.442)**4)
                rgb *= (1-.7*soot*np.clip((-z+.024)*2.8,0,1))[:,None]
            if key in '0123':
                depth = np.hypot(np.maximum(abs(x-3.17)-1.53,0),np.maximum(abs(z+.71)-.42,0))
                rgb *= (1-.28*np.exp(-depth*7))[:,None]
        assert np.isfinite(p).all() and np.isfinite(uv).all()
        assert np.allclose(np.linalg.norm(n,axis=1),1) and 0<=rgb.min()<=rgb.max()<=1
        a,b,d = p.astype('f')[index].transpose(1,0,2)
        face = np.cross(b-a,d-a)
        keep = np.linalg.norm(face,axis=1)>1.e-10
        index = index[keep]
        assert ((n[index].mean(1)*face[keep]).sum(1)>0).all(),title
        label = node if node.startswith('Joinery') or node=='Firewood cover 3' else node.rsplit(' ',1)[0]
        if key in 'BE' and name=='house/cook':
            label = node
        place(mesh(label,i,index.ravel(),POSITION=p,NORMAL=n,TEXCOORD_0=uv,COLOR_0=rgb))
        f.doc['nodes'][-1]['name'] = node
        total += len(index)
    groups.clear()
    f.save(name)
    print(name,total,'triangles,',len(f.doc['nodes']),'draws')


def beam(tint, a, b, w, h):
    """Align the long grain with the beam, including the hips and braces."""
    a,b = np.array(a),np.array(b)
    z = unit(b-a)
    x = unit(np.cross((0,1,0),z))
    rotation = np.stack((x,np.cross(z,x),z))
    plank(tint,(0,0,0),(w,h,np.linalg.norm(b-a)),.004)
    for p,n,*_ in groups[tint[0]][-6:]:
        p[:],n[:] = p@rotation+(a+b)*.5,n@rotation


def stud(tint, at, direction, r=.007):
    at = np.array(at)
    d = r*np.array(direction)
    pipe(tint,[at-d*.18,at+d*.23,at+d*.4],[r,r,.83*r],n=10)


def ironwork(tint, at, direction):
    stud(tint,at,direction,.018)
    p = np.array(at)+np.array(direction)*.006
    pipe(tint,[p,p+.009*np.array(direction)],.011,n=6)


def roof():
    # Four hipped planes with overlapping individual shakes. Shear the mitres
    # to the same hip line at every course so no corners stick through it.
    for side in range(4):
        width, depth = (1.574,1.43) if side%2==0 else (1.43,1.574)
        rot = np.array([c.rot(axis,yaw=side*tau/4) for axis in np.eye(3)])
        # Tight boarding beneath the shingles keeps daylight out of the joints.
        t = np.linspace(.009,.995,13)[:,None]
        sheathing = np.stack(np.broadcast_arrays(width*t*np.array((-1,1)),
                                                 2.691-.704*t,depth*t),axis=-1)
        surface('L9d7864',sheathing@rot,uv=sheathing[:,:,(2,0)])
        for k in range(10):
            low,high = max(.009,k*.1-.009), (k+1)*.1
            q = (low+high)*.5
            count = max(1,round(2*width*q/.148))
            panels = np.linspace(-width*q,width*q,count+1)
            panels[1:-1] += rand(-.018,.018,count-1)
            for a,b in zip(panels,panels[1:]):
                tint = rng.choice(['Sadaaa8','Sb2a49b','S92908c','S99928b','Sa19b8e'])
                plank(tint,((a+b)*.5,rand(-.0015,.0015),q*depth),
                      (b-a-.0025,.018,(high-low)*depth),.003)
                for p,n,*_ in groups['S'][-6:]:
                    t = p[:,2]/depth
                    p[:,0] *= t/q
                    p[:,1] += 2.71-.704*t+.014*(t-low)/(high-low)
                    n[:,0] *= q/t
                    n[:,2] -= n[:,0]*p[:,0]/p[:,2] + n[:,1]*(-.704+.014/(high-low))/depth
                    p[:],n[:] = p@rot,unit(n)@rot
        for sign in (-1,1):
            # Two jack rafters on either side of the common rafter.
            for off in (.29,.63):
                beam('Lbc926f',np.array((sign*width*off,1.964,depth-.035))@rot,
                     np.array((sign*width*off,2.664-.704*off,depth*off))@rot,.061,.084)
        beam('Lcdad8b',np.array((0,1.964,depth-.03))@rot,(0,2.65,0),.09,.12)
        beam('Lbc9e83',np.array((width-.09,1.974,depth-.09))@rot,(0,2.656,0),.111,.128)
        beam('Z685748',np.array((width,2.031,depth))@rot,(0,2.726,0),.087,.041)
    pipe('Z554b41',[(0,2.694,0),(0,2.725,0),(0,2.766,0),(0,2.777,0)],
         [.129,.128,.052,.034],n=32)
    # The existing hurricane lantern's handle reaches y=2.236.
    pipe('Z574a3f',[(0,2.493,0),(0,2.642,0)],.029)
    for k in range(8):
        ring = [(cos(a)*.013*(k%2),2.235+.035*k+.022*sin(a),cos(a)*.013*(1-k%2))
                for a in np.linspace(0,tau,22)]
        pipe('Z665d52',ring,.0038,n=7,cap=False)


def pavilion():
    timber, trim, peg = 'Ld5b795','L9d7864','Z594333'
    def larch():
        return rng.choice(['Le1c597','Ld6b596','Lc5ac90','Ldfbf9d'])
    for side in (-1,1):
        x,z = side*1.19,side*1.045
        for sign in (-1,1):
            end = sign*1.045
            plank('Fb9b5b1',(x,-.439,end),(.393,.264,.393),.023)
            plank(timber,(x,.804,end),(.21,2.25,.21),.011)
            for y,size in [(-.191,.247),(1.759,.253)]:
                plank(trim,(x,y,end),(size,.143,size),.009)
                for border in (-.06,.06):
                    plank('Z575046',(x,y+border,end),(size+.007,.018,size+.007),.004)
                for d in (-1,1):
                    ironwork(peg,(x+d*size/2,y,end),(d,0,0))
                    ironwork(peg,(x,y,end+d*size/2),(0,0,d))
            beam(larch(),(x,1.293,end),(x*.59,1.867,end),.092,.11)
            beam(larch(),(x,1.293,end),(x,1.867,end*.55),.092,.11)
            for f1,y in ((.239,1.563),(.382,1.74)):
                ironwork(peg,(x-side*f1,y,end+sign*.046),(0,0,sign))
                ironwork(peg,(x+side*.046,y,end-sign*f1),(side,0,0))
        for y,h in ((-.271,.174),(1.889,.154),(2.039,.066)):
            plank(timber,(0,y,z),(2.64,h,.136))
            plank(timber,(x,y,0),(.136,h,2.3))
        plank(timber,(0,1.949,side*1.383),(3.06,.13,.087))
        plank(timber,(side*1.53,1.949,0),(.087,.13,2.766))
        plank(trim,(x,.539,-.0075),(.09,.098,1.955),.009)
        for i in range(5):
            y = -.071+i*.117
            plank(larch(),(x,y,0),(.051,.095,1.94))
            for end in (-.862,.862):
                stud(peg,(x+side*.0255,y,end),(side,0,0))
        for i in range(9):
            plank(trim,(x,1.994,-.86+i*.213),(.05,.15,.05))
        # Keep all three seat boards at the contact height for Seat::bench.
        for center in (.766,.896,1.026):
            plank(larch(),(side*center,.236,-.08),(.121,.056,1.7),.007)
            for end in (-.78,.65):
                stud(peg,(side*center,.262,end),(0,1,0))
        for end in (-.78,.65):
            plank(timber,(side*.86,.019,end),(.114,.334,.122))
            plank(trim,(side*.9,.18,end),(.365,.056,.104))
            beam(trim,(side*.87,-.065,end),(side*1.036,.16,end),.064,.053)
        plank(trim,(side*.86,-.033,-.065),(.082,.066,1.421))
        beam(timber,(side*.055,.08,0),(side*.415,.506,0),.089,.09)
        plank(trim,(side*.416,.49,0),(.093,.066,.748))
    for j in range(17):
        z=-1.13+.143*j
        plank(larch(),(0,-.1605,z),(2.624,.057,.137),.004)
        for x in (-1.213,-.406,.406,1.213):
            stud(peg,(x,-.134,z),(0,1,0))
    for j in range(13):
        y=-.074+.144*j
        plank(larch(),(0,y,-1.041),(2.26,.116,.054),.004)
        for x in (-1.033,0,1.033):
            stud(peg,(x,y,-1.014),(0,0,1))
    plank(trim,(0,.807,-1.106),(.075,1.88,.079))
    plank(timber,(0,.196,0),(.17,.654,.17),.008)
    for j in range(6):
        z=-.34+.136*j
        plank(larch(),(0,.555,z),(1.16,.064,.131),.006)
        for x in (-.416,.416):
            stud(peg,(x,.585,z),(0,1,0))
    plank(timber,(0,-.304,1.34),(1.58,.088,.328),.009)
    for z in (1.25,1.45):
        plank(trim,(0,-.379,z),(1.3,.115,.11))
        for x in (-.61,.61):
            stud(peg,(x,-.262,z),(0,1,0))
    roof()
    save('nature/pavilion',dict(L='Larch pavilion with benches 2038',S='Hip roof 2039',
                                 Z='Pendant and roof cap 2040',F='Footings 2041'))


def firewood(center, radius, length, rack):
    """Split billets retain the same growth rings across their two sawn faces."""
    count = int(rng.choice((1,2,2,3,4)))
    cuts = rand(0,tau)+np.arange(count+1)*tau/count
    cuts[1:-1] += rand(-.23,.23,count-1)
    warp,seed = rand(-.1,.1),rand(0,tau)
    def shape(t):
        return 1+.038*np.cos(3*t+seed)+.025*np.sin(7*t+2*seed)+.024*np.cos(13*t+seed)
    for start, end in zip(cuts,cuts[1:]):
        spin=(start+end)*.5
        spread=.0028 if count>1 else 0
        middle = (spread*cos(spin),spread*sin(spin),rand(-.023,.023))
        shift = rand(-.007,.007,2)
        def local(v):
            points = v+middle
            return (points[...,[2,0,1]] if rack else points)+center
        def at(xy,t):
            offset = xy+shift*t
            return local(np.concatenate((offset,np.broadcast_to(t*length,offset.shape[:-1]+(1,))),axis=-1))
        t = np.linspace(-.5,.5,7)[:,None,None]
        a = np.linspace(start,end,max(9,round(46*(end-start)/tau)))
        angle = a+t[...,0]*warp
        r = radius*shape(angle)*(1+.036*t[...,0]+.018*np.sin(10*t[...,0]+angle*4))
        xy = r[...,None]*np.stack((np.cos(angle),np.sin(angle)),axis=-1)
        bark = rng.choice(['Befddc3','Bd6bdac','Bfff1d2','Be5cbb4'])
        sawn = rng.choice(['Edeb588','Edcbea4','Ed1bda6','Eeed5b4','Ef1d8b8'])
        stem = 'Wdfc8a9' if rack else 'Ue2c29c'
        surface(bark,at(xy,t),closed=count==1,ao=.65+.26*(t[...,0]+.5))
        if count>1:
            for i in (0,-1):
                section = xy[:,i,None]*np.array([0,.53,.88,.95,1])[None,:,None]
                surface(stem,at(section,t),flip=i==-1,ao=.68+.26*(t[...,0]+.5))
        for i,k in ((0,-.5),(-1,.5)):
            # Expose a narrow bark annulus around the much brighter sapwood.
            edge = xy[i]
            rim = edge[None]*np.array([1.,.959,.909])[:,None,None]
            surface(bark,at(rim,k),flip=i==0,ao=np.array([[.91],[.95],[.81]]))
            heart = edge[None]*np.array([.909,.82,0.])[:,None,None]
            uv = .5+(heart/radius)@np.array([[cos(seed),sin(seed)],[-sin(seed),cos(seed)]])/2.68
            normal = np.zeros(3)
            normal[0 if rack else 2] = 2*k
            surface(sawn,at(heart,k),uv=uv,flip=i==0,
                    normal=np.broadcast_to(normal,heart.shape[:-1]+(3,)),ao=np.array([[.79],[1.],[.91]]))
        # Radial drying checks stop short of the cambium.
        for _ in range(int(rng.integers(1,4))):
            a = rand(start+.16,end-.16)
            dist = np.linspace(.08,rand(.48,.875),6)
            a += rand(-.08,.08)*dist
            angle = a[:,None]+np.array([-.011,.011])/np.sqrt(dist[:,None])
            crack = radius*dist[:,None,None]*np.stack((np.cos(angle),np.sin(angle)),axis=-1)
            surface('B4d3726',at(crack,.5+.00046/length),flip=True)


def rack():
    wood,metal = 'Wd8ab88','M57524a'
    for k in range(7):
        for j in range(11 if k%2==0 else 10):
            z = (j-5+(k%2)/2)*.182
            center = (rand(.005,.025),.162+k*.158+rand(-.004,.004),z+rand(-.006,.006))
            firewood(center,rand(.085,.091),rand(.437,.516),True)
    for x in (-.232,.232):
        plank(wood,(x,.037,0),(.103,.074,2.38))
        top = 1.297-.151*(x-.051)
        plank(wood,(x,top-.037,0),(.094,.074,2.427))
        for sign in (-1,1):
            z=sign*1.094
            plank(wood,(x,top/2,z),(.11,top,.111))
            plank(metal,(x,.089,z),(.119,.093,.121),.005)
            for y in (.089,top-.042):
                ironwork(metal,(x+np.sign(x)*.06,y,z),(np.sign(x),0,0))
    for sign in (-1,1):
        for k in range(6):
            y=.163+k*.182
            plank('Wc39c7c',(0,y,sign*1.157),(.676,.095,.044))
            for x in (-.232,.232):
                stud(metal,(x,y,sign*1.179),(0,0,sign))
        beam(wood,(-.306,.092,0),(-.306,1.282,sign*1.096),.058,.077)
    for z in np.linspace(-1.184,1.184,5):
        plank(wood,(0,.037,z),(.64,.074,.097))
    # Folded zinc standing seams shed water over the open side.
    rotation = np.array([c.rot(axis,roll=-.151) for axis in np.eye(3)])
    def roof_slat(z,y,w,h,tint):
        plank(tint,(0,y,z),(.82,h,w),min(.003,h*.4))
        for p,n,*_ in groups['M'][-6:]:
            p[:],n[:] = p@rotation+(.051,1.323,0),n@rotation
    roof_slat(0,0,2.55,.026,'M888784')
    for z in np.linspace(-1.268,1.268,12):
        roof_slat(z,.018,.012,.02,'M74706c')
        roof_slat(z,.029,.016,.006,'M85817d')
    for x in (-.351,.453):
        plank(metal,(x,1.309-.151*(x-.051),0),(.011,.045,2.552),.003)
    save('house/woodpile',dict(B='Logs under eaves 215',E='End grain 216',
                               W='Firewood rack 217',M='Firewood cover 3'))


def clay():
    return rng.choice(['Rba6950','Ra14f38','Rbf7358','Ra8563f','R914d3b','Rb06347'])


def brick_course(center, width, height, depth, odd=False, along_z=False):
    """Running bond including half bricks at alternate returns."""
    x,y,z = center
    span = depth if along_z else width
    count = max(1,round(span/.238))
    edges = np.linspace(-span/2,span/2,count+1)
    if odd and count>1:
        edges = np.r_[edges[0],(edges[1:]+edges[:-1])*.5,edges[-1]]
    for a,b in zip(edges,edges[1:]):
        length = b-a-.008
        w,d = (width,length) if along_z else (length,depth)
        shift = (a+b)*.5
        position = (x,y,z+shift) if along_z else (x+shift,y,z)
        if not along_z and d>.395 and (a==edges[0] or b==edges[-1]):
            # Return the bond around the exposed sides of the chimney.
            brick_course(position,w,height,d,not odd,True)
        else:
            plank(clay(),position,(w+rand(-.002,.002),height-.009,d+rand(-.002,.002)),rand(.003,.007))


def wall(x,z,w,d,bottom,top,rows,side=False):
    step = (top-bottom)/rows
    plank('Jb1a99e',(x,(top+bottom)/2,z),(w-.016,top-bottom,d-.016))
    for j in range(rows):
        brick_course((x,bottom+step*(j+.5),z),w,step,d,j%2,side)


def arch():
    # Bent voussoirs span the whole depth of the firebox. The keystone stands
    # slightly proud of both the soot-blackened lining and the outer ring.
    step = 1.49/15
    for j in range(-7,8):
        tint = 'Aedc78d' if not j else rng.choice(['Adca474','Ae2b885','Ac68c63'])
        for key in (False,True):
            m = 'J8d8278' if key else tint
            size = (.9*step-(0 if key else .007),.172 if key else .194,.762 if key else .79)
            plank(m,(0,0,-.565-(0 if j else -.009)),size,.003 if key else .006)
            for p,n,*_ in groups[m[0]][-6:]:
                t = step*j+p[:,0]/.9
                radius = p[:,1]+.9
                p[:,0],p[:,1] = 3.17+radius*np.sin(t),.615+radius*np.cos(t)
                nx = n[:,0]*.9/radius
                n[:,0],n[:,1] = nx*np.cos(t)+n[:,1]*np.sin(t),n[:,1]*np.cos(t)-nx*np.sin(t)
                n[:] = unit(n)
    for sign in (-1,1):
        for j in range(6):
            plank(rng.choice(['Ad3a170','Ae2b57d','Ad6ab7e']),
                  (3.17+sign*.632,.598+j*.113,-.223),(.187,.105,.112),.006)
        plank('Ja89e85',(3.17+sign*.632,.88,-.224),(.175,.673,.096))
        # Fill the spandrels above the opening behind the curved face bricks.
        for j in range(5):
            y=1.258+j*.09
            r=np.sqrt(max(0,.843**2-(y-.655)**2))
            w=.769-r
            brick_course((3.17+sign*(r+w*.5),y,-.612),w,.09,.693,j%2)
            plank('Jb1a99e',(3.17+sign*(r+w*.5),y,-.612),(w-.006,.09,.675))


def masonry():
    # Finished flags, countertop, side piers and flue all retain the collision
    # envelope used by garden::level and world::fixtures.
    plank('J897b70',(2.05,-.525,.65),(6.49,.217,4.52),.007)
    # Three extra rows only behind the pavilion, with its own narrow footing.
    plank('J897b70',(.16,-.525,-2.285),(2.71,.217,1.35),.007)
    for j in range(-3,10):
        for i in range(-4,1 if j<0 else 8):
            k = int(rng.integers(0,4))
            tint = str(k)+['e5dcc9','d1c9be','cabfb0','ddd7ca'][k]
            plank(tint,(1.24+.54*i,-.435,.45*j-1.375),(.533,.078,.442),rand(.005,.011))
    for offset in (-1.479,-.67,.67,1.479):
        wall(3.17+offset,-.655,.18,.733,-.396,.421,10,True)
    wall(3.17,-1.082,3.126,.119,-.396,.421,10)
    plank('Tdad4c9',(3.17,.48,-.709),(3.191,.12,.934),.012)
    for sign in (-1,1):
        wall(3.17+sign*.655,-.618,.224,.707,.54,1.213,8,True)
    wall(3.17,-1.051,1.527,.151,.54,1.662,13)
    arch()
    for i in range(5):
        y = 1.71+i*.096
        w,d = 1.476-.19*i,.785-.06*i
        brick_course((3.17,y,-.671),w,.096,d,i%2)
        plank('Jb1a99e',(3.17,y,-.671),(w-.022,.096,d-.022))
    wall(3.17,-.676,.566,.522,2.142,2.554,5)
    plank('T918b82',(3.17,2.555,-.676),(.609,.046,.563),.008)
    for dx in (-.242,.242):
        for dz in (-.207,.207):
            plank('I484238',(3.17+dx,2.611,-.676+dz),(.052,.09,.052))
    plank('Tcdc8bd',(3.17,2.686,-.676),(.686,.076,.621),.013)
    # Three nested courses of seasoned firewood in the central niche.
    for i in range(3):
        for j in range(5-i):
            x = 3.17-.443+.1105*i+.221*j
            firewood((x,-.282+.192*i,-.681),rand(.099,.109),rand(.547,.621),False)


def cooking_fire():
    iron, steel = 'I322f2c','Hb6b3ad'
    plank('C383433',(3.17,.566,-.628),(1.095,.053,.644))
    plank('G922c10',(3.17,.596,-.628),(1.029,.021,.579))
    # Irregular charcoal lumps interrupt the glow of the coal bed.
    for j in range(6):
        for i in range(10):
            x = 2.691+i*.106+rand(-.013,.013)
            z = -.878+j*.098+rand(-.01,.01)
            y = rand(.606,.634)
            phase=rand(0,tau)
            tint = rng.choice(['C312929','C292526','C4f443f','C594f49','C433635','Gad3b1a'])
            a = np.linspace(0,tau,15)
            b = np.linspace(-tau/4,tau/4,10)[:,None]
            r = (.063+.008*np.sin(5*a+phase+3*b)+.005*np.sin(3*a+phase))*np.cos(b)
            r[[0,-1]]=0
            lump = np.stack(np.broadcast_arrays(x+r*np.cos(a),
                           y+.046*np.sin(b)+.14*r*np.cos(4*a),z+r*np.sin(a)),axis=-1)
            surface(tint,lump,flip=True,closed=True)
    for z in (-.918,-.291):
        pipe(iron,[(2.609,.708,z),(3.731,.708,z)],.016)
    for x in np.linspace(2.664,3.676,17):
        pipe(iron,[(x,.727,-.924),(x,.727,-.278)],.008,n=12)
    pipe(steel,[(2.604,1.275,-.533),(3.736,1.275,-.533)],.014,n=20)
    for side in (-1,1):
        x = 3.17+side*.544
        pipe(iron,[(x,1.275,-.533),(x-.027*side,1.275,-.533)],.031)
    # Twine is evaluated on exactly the same section as its smoked joint.
    for j in range(3):
        x=3.17+(j-1)*.31
        y=1.017-.052*(j%2)
        hook = [(x,y+.089,-.544),(x,1.205,-.558),(x,1.285,-.564),
                (x,1.302,-.537),(x,1.286,-.508),(x,1.244,-.508)]
        pipe(steel,spline(hook,7),.006)
        a = np.linspace(0,tau,51)
        def section(b,extra=0):
            r = np.maximum(0,np.cos(b))**.61
            r = np.where(abs(b)>1.57075,0,r)
            bump = 1+.08*np.sin(3*a+4*b+j)+.046*np.sin(7*a-3*b)+.021*np.sin(12*a+18*b)
            xx = (.116*r*bump+extra)*np.cos(a)
            zz = (.082*r*bump+extra)*np.sin(a)
            yy = .163*np.sign(np.sin(b))*abs(np.sin(b))**.82+.009*r*np.sin(a+j)
            return np.stack((x+xx+.009*np.sin(3*b),y+yy,-.55+zz),axis=-1)
        b=np.linspace(-tau/4,tau/4,40)[:,None]
        colour=.81+.105*np.cos(4*a+3*b)+.076*np.sin(11*a-16*b)
        surface(('D9c4725','Da44c29','D8a361e')[j],section(b),flip=True,closed=True,ao=colour)
        for t in (-.46,.01,.46):
            pipe('Dddaa65',section(np.array(t),.002),.0028,n=7,cap=False)


def utensils():
    iron, steel = 'I333333','Hc5c6bf'
    def turn(tint, rows):
        pipe(tint,[(2.086,y,-.653) for y,_ in rows],[r for _,r in rows],n=68)
    turn(iron,[(.541,.169),(.552,.19),(.581,.219),(.661,.244),(.687,.245),(.696,.253)])
    turn(steel,[(.694,.252),(.697,.256),(.703,.255),(.706,.248)])
    turn('I494644',[(.704,.247),(.71,.248),(.714,.233),(.728,.169),(.735,.038)])
    turn(steel,[(.733,.042),(.739,.042),(.742,.023)])
    turn(iron,[(.74,.021),(.757,.024),(.766,.042),(.777,.04),(.78,.036)])
    for side in (-1,1):
        path = [(2.086+side*u,.664+h,-.653+z) for u,h,z in
                [(.225,0,-.055),(.266,.009,-.058),(.286,.013,-.052),(.297,.014,-.032),
                 (.297,.014,.032),(.286,.013,.052),(.266,.009,.058),(.225,0,.055)]]
        pipe(iron,spline(path,5),.0085)
        for z in (-.054,.054):
            stud(steel,(2.086+side*.237,.665,-.653+z),(side,0,0),.008)
    # Edge-grain chopping board with an inlaid strip at both ends.
    plank('Oedcea2',(4.294,.5545,-.631),(.528,.029,.394),.008)
    for x in (4.063,4.525):
        plank('Ua27352',(x,.569,-.631),(.012,.002,.378),.0008)
    for j in range(2):
        x=4.178+j*.178
        plank('Uaa7146',(x,.583,-.467),(.038,.027,.185),.011)
        for z in (-.406,-.452,-.514):
            stud(steel,(x,.596,z),(0,1,0),.0042)
        plank(steel,(x,.582,-.553),(.038,.026,.014))
        if j==0:
            # Tapered chef's knife with a distinct ground bevel.
            z,width = spline([(-.56,.025),(-.661,.024),(-.731,.02),
                              (-.797,.009),(-.812,.001)],6).T
            u = np.array([-.92,-1.,-.66,.92,1.,.92,-.92])
            h = np.array([-.001,0,.002,.003,.002,-.002,-.001])
            blade = np.stack(np.broadcast_arrays(x+width[:,None]*u+.025-width[:,None],
                             .584+h+(z[:,None]+.56)*.042,z[:,None]),axis=-1)
            for k in range(len(u)-1):
                surface(steel,blade[:,k:k+2])
        else:
            pipe(steel,[(x,.581,-.55),(x,.575,-.707)],.006)
            for d in (-1,1):
                pipe(steel,spline([(x,.576,-.666),(x+d*.015,.576,-.702),
                                   (x+d*.014,.574,-.785),(x+d*.013,.574,-.823)],6),
                     np.linspace(.005,.0013,19),n=10)


def barbecue():
    masonry()
    cooking_fire()
    utensils()
    keys = 'CGAJTR0123UIHDO'
    labels = {key:'Joinery '+str(i) for i,key in enumerate(keys)}
    labels.update(B='Split bark',E='Sawn ends')
    save('house/cook',labels)


if __name__ == '__main__':
    textures()
    pavilion()
    rack()
    barbecue()
