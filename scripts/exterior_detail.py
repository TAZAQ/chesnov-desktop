"""Outdoor joinery pass. Run after interior_detail.py, using NumPy and Pillow.
The three shell-side GLBs carry their own bake marker. Units are metres.
"""
from math import cos, sin, tau, pi
import numpy as np
from PIL import Image
import cottage as c
from cottage import f
import interior_detail as d


def swatches():
    """Quarter-sawn larch and exposed concrete. All channels wrap periodically."""
    n = 1024
    rng = np.random.default_rng(952)
    y,x = np.indices((n,n),dtype=np.float32)/n

    def noise(w, h=None):
        h = h or w
        a = rng.standard_normal((h,w),dtype=np.float32)
        a = np.pad(a,((0,1),(0,1)),mode='wrap')
        xx,yy = x*w,y*h
        i,j = xx.astype(np.int32),yy.astype(np.int32)
        u,v = xx-i,yy-j
        return ((a[j,i]*(1-u)+a[j,i+1]*u)*(1-v)
                +(a[j+1,i]*(1-u)+a[j+1,i+1]*u)*v).astype(np.float32)

    def store(name, rgb):
        path = f.ROOT/'textures'/('exterior-'+name+'.jpg')
        Image.fromarray(rgb.clip(0,255).astype('uint8')).save(path,quality=94,subsampling=0)

    def surface(name, albedo, height, roughness, cavities):
        dx = np.roll(height,1,1)-np.roll(height,-1,1)
        dy = np.roll(height,-1,0)-np.roll(height,1,0)
        normal = d.unit(np.stack((dx,dy,np.ones_like(dx)*2),-1))
        store(name,albedo)
        store(name+'-normal',127.5+127.5*normal)
        store(name+'-arm',np.stack((255-cavities,roughness,np.zeros_like(dx)), -1))

    # Fibres bend around a branch collar. The darker heart and checking
    # penetrate the surface and also affect the roughness map.
    drift = .009*noise(4,4)+.003*noise(9,8)+.001*noise(28,16)
    knot = np.zeros_like(x)
    bark = .045*noise(153,177)
    for i in range(24):
        cx,cy = rng.uniform(0,1,2)
        r = rng.uniform(.006,.026)
        u = ((x-cx+.5)%1-.5)/r
        v = ((y-cy+.5)%1-.5)*rng.uniform(1.05,2.25)/r
        rho = np.sqrt((u+rng.uniform(-.45,.45)*v)**2+v*v)+bark
        drift += .79*r*np.tanh(u*2)*np.exp(-.65*(u*u+.15*v*v))
        core = .54+.19*np.sin(rho*29)+.32*np.exp(-rho*rho*4.5)
        knot += rng.uniform(.61,1.3)*((rho<.94)*core+.66*np.exp(-((rho-.98)/.108)**2))
    u = x+drift
    phase = u*129+1.54*np.sin(tau*(u*6+y))+.39*np.sin(tau*(u*13-y*2))+.11*noise(43,15)
    summer = ((1+np.cos(tau*phase))/2)**4
    filament = noise(980,44)
    ribs = noise(330,7)+.4*noise(110,24)
    checks = np.maximum(0,noise(529,12)+.4*filament-1.68)
    stain = noise(14,3)+.27*noise(59,7)
    flecks = noise(n)
    light = 7*ribs+7*filament+4*flecks+6*stain-29*summer-42*knot-48*checks
    color = [172,124,83]+light[...,None]*[1,.89,.73]+stain[...,None]*[1,3,6]
    height = .064*filament-.23*summer-.37*knot-.7*checks+.044*ribs+.04*flecks
    surface('larch',color,height,170+10*filament+14*stain+15*summer,42*knot+46*checks)

    # Fine aggregate interspersed with dark voids left by entrained air.
    grit = noise(318)
    mottling = noise(6)+.58*noise(14)+.46*noise(40)+.35*noise(83)
    pores = np.clip((noise(132)+.22*grit-1.27)*1.64,0,1)
    sand = np.clip((grit+.29*flecks-1.18)*1.46,0,1)
    dust = noise(740)
    stains = noise(33,5)+.52*noise(124,14)
    value = 8*mottling+6*grit+7*dust+4*stains+4*flecks-43*pores-31*sand
    cast = [158,151,139]+value[...,None]+stains[...,None]*[-2,0,1]
    relief = .063*grit+.042*dust+.039*flecks-.62*pores-.22*sand+.051*mottling
    surface('cast',cast,relief,207+12*dust+9*stains,72*pores+41*sand)
    store('zinc-arm',np.stack((246-7*grit,137+14*stains+12*dust,237-11*stains),-1))


def pbr(material, tile, rgb):
    m = f.doc['materials'][material]
    p = m['pbrMetallicRoughness']
    p.update(baseColorFactor=[*rgb,1],roughnessFactor=1.,metallicFactor=0.,
             baseColorTexture=d.texture('exterior-'+tile),
             metallicRoughnessTexture=d.texture('exterior-'+tile+'-arm'))
    m['normalTexture'] = d.texture('exterior-'+tile+'-normal')
    m['occlusionTexture'] = p['metallicRoughnessTexture']


def hardware():
    zinc = c.mat("Folded graphite zinc","626467",.84,.93)
    metal = c.mat("Burnished steel","ae9d83",.82,.38)
    seal = c.mat("EPDM","2c2926",.1,.69)
    for mat in f.doc['materials']:
        if mat['name'] in ('Zinc roof','Folded graphite zinc'):
            mat['pbrMetallicRoughness'].update(
                metallicRoughnessTexture=d.texture('exterior-zinc-arm'),
                metallicFactor=.85,roughnessFactor=.94)
    return zinc,metal,seal


def fixing(m, p, axis, r):
    # Slightly countersunk seat. A broad bevel catches light around the screw.
    direction = np.array(axis)
    seat = np.array(p)
    c.tube(m,seat-r*.3*direction,seat+r*.26*direction,r,r*.79,n=16)


def larch(i, rgb):
    p = c.prim(i)
    pbr(p['material'],'larch',rgb)
    uv = c.data(p['attributes']['TEXCOORD_0'])
    uv[:] *= [.91,.79]


def foundation(cast, zinc, seal):
    # Outer face, run direction and local height. The porch datum is at
    # z=8.7, the terrace sits on piers and has a ventilated timber skirt.
    for x,z,w,angle,top in [
        (-4.74,3.35,11.06,-pi/2,-.174), (4.74,1.88,8.12,pi/2,-.174),
        (-1.555,8.968,6.37,0,-.174), (4.515,8.968,2.24,0,-.174),
        (5.652,7.355,3.26,pi/2,-.118), (5.19,5.75,.93,pi,-.118)]:
        normal = c.rot(f.Z,angle)
        def local(a,h,b):
            return f.add((x,h,z),c.rot((a,0,b),angle))
        count = round(w/1.065)
        size = w/count
        for j in range(count):
            u = (j+.5)*size-w/2
            c.box(cast,local(u,top-.522,-.057),(size-.005,1.044,.114),angle,radius=.006)
            # Shallow round form-tie sockets at the ends of each pour.
            for s in (-1,1):
                point = local(u+s*(size*.5-.122),top-.158,0)
                c.tube(seal,f.add(point,normal,-.003),f.add(point,normal,.002),.017,n=18)
                c.tube(cast,point,f.add(point,normal,.0026),.013,.011,n=18)
        c.box(zinc,local(0,top-.002,-.009),(w+.016,.021,.156),angle,radius=.003)
        c.box(zinc,local(0,top-.024,.063),(w+.017,.033,.011),angle,radius=.003)
        if w>5:
            u = .28*w
            c.box(seal,local(u,top-.184,.005),(.332,.136,.013),angle)
            for k in range(6):
                c.box(zinc,local(u,top-.233+.02*k,.018),(.325,.004,.024),angle,tilt=.34)
            for s in (-1,1):
                c.box(zinc,local(u+s*.166,top-.184,.013),(.013,.146,.034),angle)


def drainage(zinc,metal,seal,cast):
    for sign,z in [(-1,8.661),(1,-1.805)]:
        def point(x,y):
            return (x*sign,y,z)
        # Half-round gutter, rolled lip and hook straps beneath the eaves.
        t=np.linspace(0,pi,29)
        def gutter(a,b,r):
            bands=np.array([np.stack((sign*(5.527+r*np.cos(t)),3.45-r*np.sin(t),
                                     np.full_like(t,s)),axis=-1) for s in (a,b)])
            d.grid(zinc,bands[::-sign])
        gutter(-3.058,9.754,.072)
        c.tube(zinc,(sign*5.599,3.45,-3.058),(sign*5.599,3.45,9.754),.007)
        for end in (-3.058,9.754):
            face=np.stack((sign*(5.527+.072*np.cos(t)),3.45-.072*np.sin(t),
                           np.full_like(t,end)),axis=-1)
            d.grid(zinc,np.stack((face,face+[0,0,.005])))
            d.grid(zinc,np.stack((face,face*[1,0,1]+[0,3.45,0]))[:,1:-1])
        for a in np.linspace(-2.968,9.664,22):
            gutter(a-.014,a+.014,.076)
            c.box(zinc,(5.486*sign,3.386,a),(.039,.08,.028))
        # A continuous bent pipe extends to a kicked-out shoe. Each section
        # has a proper circular cross-section perpendicular to its centreline.
        route=[point(5.527,3.408),point(5.527,3.286)]
        for a in np.linspace(0,pi/2,14)[1:]:
            route.append(point(5.418+.109*cos(a),3.286-.109*sin(a)))
        for a in np.linspace(0,pi/2,15):
            route.append(point(5.061-.157*sin(a),3.02+.157*cos(a)))
        for a in np.linspace(0,pi/3,12):
            route.append(point(5.018-.114*cos(a),-.235-.114*sin(a)))
        route.append(point(5.071,-.394))
        line=np.array(route)
        tangent=d.unit(np.gradient(line,axis=0))
        out=np.cross(tangent,f.Z)
        angle=np.linspace(0,tau,49)[:,None]
        normals=np.cos(angle)*f.Z+np.sin(angle)*out[:,None]
        d.grid(zinc,line[:,None]+normals*.048,normal=normals)
        c.tube(seal,f.add(line[-1],tangent[-1],-.009),line[-1],.046,n=48)
        c.tube(zinc,point(5.527,3.338),point(5.527,3.404),.052,.07)
        for y in [2.841,1.374,.029]:
            c.tube(zinc,point(4.904,y-.021),point(4.904,y+.021),.054)
            c.tube(metal,point(4.904,y+.012),point(4.904,y+.02),.055)
            c.box(zinc,point(4.83,y),(.136,.032,.034))
            for s in (-1,1):
                c.box(zinc,(sign*4.904,y,z+.059*s),(.022,.035,.027))
                fixing(metal,(sign*4.917,y,z+.059*s),(sign,0,0),.007)
        c.box(cast,point(4.972,-.821),(.254,.685,.324),radius=.013)
        for s in (-1,1):
            c.box(cast,(sign*4.972,-.467,z+.15*s),(.254,.043,.027))
        for j in range(10):
            c.box(zinc,(sign*4.976,-.477,z-.115+j*.025),(.22,.012,.008))


def gables(cedar,zinc,metal):
    # The west bedroom and projecting washroom use the same facing as
    # the main cabin but stop at their own window openings.
    for sign,x,a,b,h,window in [
            (-1,4.797,5.072,8.9,3.63,(6.71,1.35,1.09,2.38)),
            (1,4.797,3.53,5.88,3.63,None),
            (1,5.697,5.88,8.88,3.22,(6.60,.85,1.78,2.51))]:
        n=round((b-a)/.153)
        width=(b-a)/n
        for j in range(n):
            z=a+(j+.5)*width
            runs=[(-.143,h)]
            if window:
                center,w,low,high=window
                if abs(z-center)<w/2+.033:
                    runs=[(-.143,low-.04),(high+.04,h)]
            for low,high in runs:
                if high-low<=.02:
                    continue
                c.box(cedar,(sign*x,(low+high)*.5,z),(.041,high-low,width-.004),radius=.003)
        if window:
            center,w,low,high=window
            for z in (center-w/2,center+w/2):
                c.box(cedar,(sign*(x+.021),(low+high)*.5,z),(.068,high-low+.105,.086))
            for y in (low,high+.058):
                c.box(zinc,(sign*(x+.04),y,center),(.206,.016,w+.205),roll=-.091*sign)
                c.box(zinc,(sign*(x+.136),y-.023,center),(.014,.036,w+.205))
    # Cap flashing above each horizontal clerestory. Rivets and screws sit
    # only on solid trim and battens, never in the glazing.
    for z in (.115,3.46):
        for y in (2.31,3.056):
            c.box(zinc,(-4.846,y+.033,z),(.222,.014,2.86),roll=.12)
            c.box(zinc,(-4.949,y+.006,z),(.013,.041,2.86))
        for s in (-1,1):
            c.box(zinc,(-4.794,2.684,z+1.342*s),(.143,.687,.046))
    for sign in (-1,1):
        for z in (-2.056,8.937):
            for y in np.arange(.145,3.6,.623):
                fixing(metal,(sign*4.815,y,z),(sign,0,0),.008)
    boards=c.vertices(0).reshape(-1,48,3)
    battens=boards[boards[:,:,2].mean(1)>9.02]
    for board in battens:
        x=board[:,0].mean()
        for y in (.238,1.28,2.329,3.335):
            if board[:,1].min()<y<board[:,1].max():
                fixing(metal,(x,y,board[:,2].max()),f.Z,.0055)


def roof():
    larch(0,(.59,.48,.42))
    zinc,metal,seal=hardware()
    cast=c.mat("Board-formed concrete","ffffff")
    pbr(cast,'cast',(.71,.74,.72))
    cedar=c.mat("Bay siding","ffffff")
    pbr(cedar,'larch',(.46,.382,.317))
    foundation(cast,zinc,seal)
    drainage(zinc,metal,seal,cast)
    gables(cedar,zinc,metal)


def leaves(rng, clusters):
    # A few curled birch leaves and paired pine needles trapped behind the rails.
    ochre=c.mat("Dry birch","aa6b2b",0,.89)
    russet=c.mat("Weathered birch","805231",0,.94)
    twig=c.mat("Pine needles","68502b",0,.83)
    for x,z in clusters:
        for i in range(7):
            angle=rng.uniform(-pi,pi)
            centre=(x+rng.uniform(-.135,.135),.0014,z+rng.uniform(-.068,.068))
            rot=c.rotation(angle)
            if i>=3:
                for s in (-1,1):
                    end=c.rot((.007*s,.0009,rng.uniform(.058,.093)),angle)
                    c.tube(twig,centre,f.add(centre,end),.00087,.00022)
                continue
            length=rng.uniform(.046,.077)
            u,t=np.meshgrid(np.linspace(-1,1,7),np.linspace(.016,.984,24))
            width=length*.32*np.sin(pi*t)**.77*(1+.043*np.sin(23*pi*t))
            y=.003*(1-abs(u))+.006*t**5+.002*np.sin(3*t)*u+.002*abs(u)
            sheet=np.stack((width*u,y,length*t),-1)
            d.grid(ochre if i==1 else russet,sheet @ rot+centre)
            stem=(sheet[:,3] @ rot)+centre+[0,.00022,0]
            c.line(twig,.00036,f.add(centre,c.rot((0,.001,-.017),angle)),*stem[::3])


def deck():
    # Keep the original shadowed subfloor beneath the drainage gaps. The
    # walkable datum stays at zero, including at the sliding door and stair.
    floor=c.vertices(0)
    floor[floor[:,1]>-.01,1]=-.039
    c.bounds(0)
    larch(3,(.49,.402,.34))
    larch(4,(.36,.31,.29))
    zinc,metal,seal=hardware()
    rng=np.random.default_rng(814)
    finish=[]
    for i,base in enumerate([(.339,.521,.78),(.279,.44,.693),(.36,.499,.679)]):
        m=c.mat('Weathered larch '+str(i),'ffffff')
        pbr(m,'larch',base)
        finish.append(m)
    boards=26
    for i in range(boards):
        # Butt joints are staggered over joists on 450 mm centres.
        z=-6+(i+.5)*(4/boards)
        first=int(rng.integers(3,10))
        joins=[0,first,min(first+int(rng.integers(7,10)),17),20]
        for j,k in zip(joins,joins[1:]):
            x=-4.5+.225*(j+k)
            m=finish[int(rng.integers(3))]
            uv=f.texcoords[f.node,m]
            offset=len(uv)
            c.box(m,(x,-.0196,z),(.45*(k-j)-.004,.0392,4/boards-.006),radius=.0035)
            uv[offset:]=(np.array(uv[offset:])/[1.035,2.28]+rng.random(2)).tolist()
        for j in range(21):
            x=-4.5+.45*j
            offsets=[.036] if j==0 else [-.036] if j==20 else [-.031,.031] if j in joins else [0]
            for dx in offsets:
                for side in (-1,1):
                    p=(x+dx+rng.uniform(-.003,.003),.00006,z+side*.046)
                    fixing(metal,p,f.Y,.0047)
                    c.box(seal,f.add(p,f.Y,.00126),(.0038,.00034,.00084),yaw=rng.uniform(0,pi))
    for x,z in [*((x,-5.985) for x in np.linspace(-4.431,4.431,6)),
                *((s*4.431,z) for s in (-1,1) for z in (-2.085,-3.385,-4.685))]:
        c.box(zinc,(x,.121,z),(.153,.024,.153),radius=.003)
        c.box(zinc,(x,1.094,z),(.154,.009,.154),radius=.002)
        for axis in (f.X,f.Z):
            for sign in (-1,1):
                for h in (.242,.813):
                    p=f.add((x,h,z),axis,.0605*sign)
                    fixing(zinc,p,np.array(axis)*sign,.0125)
                    fixing(metal,f.add(p,axis,.0031*sign),np.array(axis)*sign,.0076)
    leaves(rng,[(-3.13,-5.77),(-.535,-5.834),(1.77,-5.78),(4.17,-3.76),(-4.04,-3.97)])


def entrance():
    larch(0,(.59,.48,.405))
    zinc,metal,seal=hardware()
    rail=c.mat("Porch handrail","ffffff")
    pbr(rail,'larch',(.54,.433,.36))
    cast=c.mat("Porch footing","ffffff")
    pbr(cast,'cast',(.71,.74,.72))
    # Entrance is already translated 3.2 metres forward by the layout.
    c.box(rail,(2.46,-.115,7.551),(3.114,.09,.06))
    for sign in (-1,1):
        col=2.46+sign*1.432
        c.box(cast,(col,-.46,7.506),(.246,.811,.246),radius=.014)
        c.box(zinc,(col,.069,7.506),(.161,.138,.161),radius=.007)
        c.box(zinc,(col,.138,7.506),(.17,.019,.17),radius=.004)
        for y in (.075,2.11,2.55):
            if y>2:
                c.box(zinc,(col,y,7.59),(.128,.104,.019))
            for dx in (-.039,.039):
                fixing(metal,(col+dx,y,7.587 if y<2 else 7.6),f.Z,.011)
        # Carry the guard around the porch, then follow the pitch of the stair.
        x=2.46+sign*.903
        c.box(rail,((x+col)/2,.88,7.506),(.53,.076,.085),radius=.009)
        for j in range(3):
            c.box(rail,(x+sign*(.134+.116*j),.422,7.506),(.039,.844,.039))
        for z,y in ((7.506,0),(8.584,-.692)):
            c.box(rail,(x,y+.442,z),(.104,1.016,.104),radius=.006)
            c.box(zinc,(x,y+.057,z),(.113,.105,.113))
            c.box(zinc,(x,y+.953,z),(.119,.021,.119))
            c.box(rail,(x,y+.972,z),(.106,.02,.106))
            for h in (.041,.076):
                fixing(metal,(x+sign*.0565,y+h,z),(sign,0,0),.0068)
        angle=np.arctan2(.692,1.078)
        for h,size in ((.893,(.089,.075,1.281)),(.149,(.041,.039,1.281))):
            c.box(rail,(x,h-.346,8.045),size,tilt=angle,radius=.008)
        for j in range(1,8):
            c.box(rail,(x,.52-j*.0865,7.506+j*1.078/8),(.034,.734,.034))
        for j in range(4):
            y=-(j+1)*.173
            for z in (-.079,.089):
                fixing(metal,(2.46+sign*.799,y,7.763+.272*j+z),f.Y,.0067)
                fixing(metal,(-4.614-.27*j+z,y,-5.935+sign*.485),f.Y,.0067)
        c.box(cast,(2.46+sign*1.357,-.55,6.636),(.093,.948,1.91),radius=.006)
        for z in np.linspace(5.87,7.418,4):
            fixing(seal,(2.46+sign*1.4035,-.221,z),(sign,0,0),.016)
    for x in (1.281,3.607):
        c.box(zinc,(x,1.654,5.984),(.195,.033,.23))
        for y in (1.678,1.998):
            c.box(metal,(x,y,5.984),(.184,.009,.214))
        for dx in (-.079,.079):
            for dz in (-.08,.08):
                c.box(zinc,(x+dx,1.839,5.995+dz),(.015,.318,.015))
        c.tube(metal,(x,2.038,5.984),(x,2.07,5.984),.021,.011)
    c.box(zinc,(1.611,1.261,5.828),(.079,.149,.041))
    c.tube(metal,(1.611,1.258,5.846),(1.611,1.258,5.857),.025)
    c.tube(seal,(1.611,1.258,5.857),(1.611,1.258,5.862),.019)
    for y in (1.205,1.317):
        fixing(metal,(1.611,y,5.849),f.Z,.004)
    leaves(np.random.default_rng(143),[(1.26,6.715),(3.59,7.245)])


def bake(name, generate):
    path='house/'+name
    doc=c.raw(path)
    extras=doc['asset'].setdefault('extras',{})
    if extras.get('exterior'):
        return
    c.palette.clear()
    f.node='Exterior'
    generate()
    for key,(positions,normals,indices) in f.batches.items():
        assert len(positions)==len(normals)==len(f.texcoords[key])
        assert np.isfinite(positions).all() and np.isfinite(normals).all()
        assert np.min(indices)>=0 and np.max(indices)<len(positions)
    extras['exterior']=True
    print(name,sum(len(group[2])//3 for group in f.batches.values()),'additional triangles')
    f.save(path)


if __name__=='__main__':
    swatches()
    bake('roof',roof)
    bake('deck',deck)
    bake('entrance',entrance)
