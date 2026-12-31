"""Bake the lakeside kitchen and banya; run after exterior_detail.py.
World-space metres, +Y up. Door leaves and the original fittings live in the scene.
"""
from math import atan, cos, sin, pi, tau
import random

import numpy as np
import cottage as c
from cottage import f, mat, tube, line, soft
import exterior_detail as exterior
import interior_detail as d


def palette():
    c.begin()
    global larch, cedar, ash, roof, base, amber, slate, brass, pine
    larch = mat('Smoked larch', 'ffffff')
    cedar = mat('Honey larch', 'ffffff')
    base = mat('Cast plinth', 'ffffff')
    exterior.pbr(larch, 'larch', (.39, .46, .52))
    exterior.pbr(cedar, 'larch', (.87, .93, 1.))
    exterior.pbr(base, 'cast', (.51, .51, .51))
    roof = mat('Standing seam', '4c565d', .88, .89)
    f.doc['materials'][roof]['pbrMetallicRoughness']['metallicRoughnessTexture'] = d.texture('exterior-zinc-arm')
    ash = mat('Cabin cedar', 'ffead1', tex='oak_veneer_01_diff_1k.jpg')
    pine = mat('Oiled elm', 'e0b588', tex='oak_veneer_01_diff_1k.jpg')
    amber = mat('Warm inset', 'fff3cc', emit=[1., .57, .23])
    slate, brass = c.black(), c.trim()


def block(m, p, size, tilt=0):
    """Metric UVs run along timber. Use square edges for long straight cuts."""
    w, h, depth = size
    assert min(size) > 0
    def at(x, y, z):
        return f.add(p, c.rot((x*w*.5, y*h*.5, z*depth*.5), tilt=tilt))

    for s in (-1, 1):
        for face, dims in (
            ([at(s*x,y,s) for x,y in [(-1,-1),(1,-1),(1,1),(-1,1)]], (w,h)),
            ([at(s,y,-s*z) for z,y in [(-1,-1),(1,-1),(1,1),(-1,1)]], (depth,h)),
            ([at(x,s,-s*z) for x,z in [(-1,-1),(1,-1),(1,1),(-1,1)]], (w,depth)),
        ):
            u, v = dims
            if u > v:
                face = face[1:] + face[:1]
                u, v = v, u
            a, b = p[0]*.53+p[2], p[1]*.54+p[2]*.74
            c.quad(m, *face, (a, b, a+u, b+v*.63))


def wall(axis, plane, a, b, y, top, openings, outside=0, thickness=.14):
    """Coordinates along the run are Z for an X wall and X for a Z wall.
    Opening tuples contain clear centre, width, sill, head and pane count.
    """
    def panel(m, left, right, bottom, head, offset=0, depth=thickness):
        mid = (left+right)*.5
        w, h = right-left, head-bottom
        if w <= 0 or h <= 0:
            return
        if axis == 'x':
            block(m, (plane+offset,(head+bottom)/2,mid), (depth,h,w))
        else:
            block(m, (mid,(head+bottom)/2,plane+offset), (w,h,depth))

    def solid(left, right, low, high):
        if high <= low or right <= left:
            return
        panel(ash, left, right, low, high)
        if outside:
            panel(larch, left, right, low, high, outside*(thickness/2+.011), .022)
            for x in np.arange(a+.058, b, .139):
                if left+.012 < x < right-.012:
                    panel(cedar, x-.011, x+.011, low, high, outside*(thickness/2+.032), .022)
        for side in (-1, 1):
            if side != outside and low == y:
                panel(pine, left, right, y, y+.083, side*(thickness/2+.006), .014)

    cursor = a
    for mid, width, sill, head, panes in openings:
        lo, hi = mid-width/2, mid+width/2
        solid(cursor, lo, y, top)
        solid(lo, hi, y, y+sill)
        solid(lo, hi, y+head, top)
        frame = .057
        for l, r in [(lo-frame,lo),(hi,hi+frame)]:
            panel(cedar,l,r,y+sill,y+head,0,thickness+.104)
        panel(cedar,lo-frame,hi+frame,y+head,y+head+frame,0,thickness+.104)
        if outside:
            panel(roof,lo-.075,hi+.075,y+head+.056,y+head+.07,outside*(thickness/2+.033),.08)
        if panes:
            panel(pine,lo-.079,hi+.079,y+sill-.051,y+sill,0,thickness+.152)
            for h in (y+sill,y+head-.027):
                panel(slate,lo,hi,h,h+.027,0,.089)
            for x in (lo,hi-.027):
                panel(slate,x,x+.027,y+sill+.027,y+head-.027,0,.089)
            for i in range(1, panes):
                x = lo+width*i/panes
                panel(slate,x-.025,x+.025,y+sill,y+head,0,.098)
            # One two-sided pane per opening, preventing double reflection.
            def glass_pt(t, h):
                return (plane,h+y,t) if axis == 'x' else (t,h+y,plane)
            c.quad(c.glass(),glass_pt(lo,sill),glass_pt(hi,sill),
                   glass_pt(hi,head),glass_pt(lo,head))
        else:
            # Rebates on the side opposite the swing cover the daylight gap
            # around the 56 mm door leaves without clipping moving hinges.
            # The kitchen opens inwards and the sauna outwards. Both
            # open towards the same side in the buildings' local space.
            stop = -.043
            for l, r in [(lo,lo+.05),(hi-.05,hi)]:
                panel(larch,l,r,y,y+head,stop,.024)
            panel(larch,lo+.05,hi-.05,y+head-.023,y+head,stop,.024)
            if outside:
                panel(roof,lo-.057,hi+.057,y,y+.007,0,thickness+.164)
        cursor = hi
    solid(cursor, b, y, top)


def shell(x0, x1, z0, z1, y, bath):
    x, z = (x0+x1)/2, (z0+z1)/2
    w, depth = x1-x0, z1-z0
    top = y+2.67
    block(base,(x,y-.475,z),(w-.17,.67,depth-.17))
    block(larch,(x,y-.105,z),(w+.06,.17,depth+.06))
    block(roof,(x,y-.042,z),(w+.09,.023,depth+.09))
    floor = mat('Waxed flooring', 'ffe9ce', tex='plank_flooring_04_diff_2k.jpg')
    fm = f.doc['materials'][floor]
    fm['normalTexture'] = d.texture('plank_flooring_04_nor_gl_2k')
    fm['pbrMetallicRoughness']['metallicRoughnessTexture'] = d.texture('plank_flooring_04_arm_2k')
    block(floor,(x,y-.014,z),(w,.028,depth))
    f.texcoords[f.node,floor][:] = (np.array(f.texcoords[f.node,floor])*.47).tolist()
    entry = (-11.48 if bath else -3.85, 1.24, 0, 2.26, 0)
    # A shallow service recess leaves the original worktop backsplash exposed.
    east = .14 if bath else .112
    wall('x',x0+.07,z0,z1,y,top,
         [(-13.94,1.08,1.52,2.22,1)] if bath else
         [(-5.31,1.03,.53,2.26,1),entry,(-2.39,1.03,.53,2.26,1)], -1)
    wall('x',x1-east/2,z0,z1,y,top,
         [(-13.84,.76,1.64,2.19,1),entry] if bath else [], 1, east)
    wall('z',z0+.07,x0+.14,x1-east,y,top,
         [(-8.90,1.98,1.29,2.21,2)] if bath else [(8.46,3.04,.71,2.29,3)], -1)
    wall('z',z1-.07,x0+.14,x1-east,y,top,
         [(-6.96,1.64,1.03,2.26,2)] if bath else [(8.56,3.26,.45,2.29,3)], 1)
    for edge in (x0,x1):
        for side in (z0,z1):
            block(larch,(edge,(top+y)/2,side),(.12,top-y,.12))
    if bath:
        block(ash,(x,y+2.635,z),(w,.05,depth))
    pitch = .53
    ridge = top+depth*pitch/2
    half = depth/2+.39
    angle = atan(pitch)
    length = half/cos(angle)
    for sign, edge, thickness in [(-1,x0,.14),(1,x1,east)]:
        for xx,m in [(edge,larch),(edge-sign*thickness,ash)]:
            c.quad(m,(xx,top,z-depth/2),(xx,top,z+depth/2),
                   (xx,ridge-.002,z+.004),(xx,ridge-.002,z-.004),(0,0,depth,1.3))
            f.texcoords[f.node,m][-2:] = [(depth/2+.004,0),(depth/2-.004,0)]
        block(cedar,(edge,(top-.052),z),(.24,.124,depth+.17))
        for dz in np.arange(-depth/2+.08,depth/2,.139):
            h = pitch*(depth/2-abs(dz))
            block(cedar,(edge+sign*.026,top+h/2,z+dz),(.052,h,.022))
    for sign in (-1,1):
        center = (x,ridge-pitch*half/2,z+sign*half/2)
        def sloped(m, dx, dy, width, height):
            p = f.add(center, (dx,dy*cos(angle),sign*dy*sin(angle)))
            block(m,p,(width,height,length+.026),sign*angle)
        sloped(cedar,0,.045,w+.79,.099)
        sloped(roof,0,.123,w+.86,.061)
        for dx in np.linspace(-w/2-.395,w/2+.395,15):
            sloped(roof,dx,.178,.018,.052)
        for dx in np.linspace(-w/2-.34,w/2+.34,9):
            if bath and abs(dx) < w/2:
                # Only expose rafter tails outside the flat sauna ceiling.
                v = c.rot((dx,-.063,sign*(length/2-.215)),tilt=sign*angle)
                block(larch,f.add(center,v),(.092,.139,.435),tilt=sign*angle)
            else:
                sloped(larch,dx,-.063,.092,.139)
        for dx in (-w/2-.41,w/2+.41):
            sloped(roof,dx,.042,.044,.23)
    block(roof,(x,ridge+.157,z),(w+.89,.109,.14))
    block(larch,(x,ridge-.074,z),(w+.8,.226,.17))
    # Entrance lights share the same day/dusk switch as the main building.
    for dz in (-.762,.762):
        direction = 1 if bath else -1
        edge = x1 if bath else x0
        lx, lz = edge+direction*.15, entry[0]+dz
        block(slate,(edge+direction*.084,y+1.79,lz),(.094,.284,.114))
        opal = mat('Lantern diffuser','ffdeb0',emit=[1,.52,.2])
        tube(opal,(lx,y+1.66,lz),(lx,y+1.92,lz),.056)
        for h in (1.647,1.933):
            tube(slate,(lx,y+h-.019,lz),(lx,y+h+.019,lz),.069)
        for az in (0,pi/2,pi,3*pi/2):
            block(brass,(lx+.057*cos(az),y+1.79,lz+.057*sin(az)),(.007,.264,.007))
    return ridge


def pendant(x,y,z,ceiling,r):
    tube(slate,(x,y,z),(x,ceiling,z),.008)
    tube(brass,(x,y+.055,z),(x,y+.18,z),r*.19)
    tube(slate,(x,y,z),(x,y+.134,z),r,r*.28)
    tube(amber,(x,y-.014,z),(x,y,z),r*.96)
    tube(brass,(x,y-.004,z),(x,y+.007,z),r*1.01)


def turn(m, x, y, z, profile, segments=32):
    """Turn a radial profile (radius, height), including the visible inner lip."""
    angle = np.linspace(0, -tau, segments+1)
    rings = np.array([np.stack((x+r*np.cos(angle),np.full_like(angle,y+h),z+r*np.sin(angle)),1)
                      for r,h in profile])
    d.grid(m,rings)


def leaves(seed, x, y, z, spread, height, count, hanging=False):
    """Birch sprays, loose stems for the table or a bound bunch in the steam room."""
    rng = random.Random(seed)
    greens = [mat('Birch leaf', '50662d', rough=.78), mat('Birch tip','839343',rough=.79)]
    for i in range(count):
        a = i*2.399
        radius = spread*rng.uniform(.35,1)
        p = np.array([x,y,z])
        delta = np.array([cos(a)*radius, height*rng.uniform(.74,1), sin(a)*radius*(.37 if hanging else 1)])
        # Light stems converge into a single cut handle at the base.
        tube(cedar,p,p+delta,.0027,.001)
        for n in range(7):
            point = p+delta*(.35+.098*n)
            az = a+(-1 if n%2 else 1)*1.13
            width = rng.uniform(.020,.034)
            side = np.array([sin(az),0,-cos(az)])*width
            length = np.array([cos(az),-.62 if hanging else .52,sin(az)])*width*2.63
            mid = point+length*.44
            rib = mid+(0,.013,0)
            tip = point+length
            m = greens[rng.randrange(2)]
            c.quad(m,point,mid+side,tip,rib)
            c.quad(m,point,rib,tip,mid-side)


def tableware():
    glaze = mat('Celadon','829c94',rough=.24)
    ivory = c.white()
    flax = mat('Washed linen','f1ddba')
    for x,s in [(7.89,-1),(8.89,1)]:
        # Two breakfast settings, stacked stoneware and enamel mugs.
        z = -5.14
        c.box(flax,(x,.778,z),(.39,.005,.54))
        turn(ivory,x,.781,z,[(.078,0),(.085,.004),(.137,.024),(.136,.032),
                             (.129,.034),(.086,.015),(.001,.013)],48)
        turn(glaze,x,.795,z,[(.044,0),(.057,.009),(.079,.056),(.08,.071),
                            (.073,.071),(.064,.042),(.048,.014),(.002,.012)])
        mx, mz = x+.112*s, z+.2*s
        turn(glaze,mx,.782,mz,[(.031,0),(.039,.004),(.044,.094),(.04,.097),(.036,.086)])
        tube(mat('Tea','6b391c',rough=.12),(mx,.859,mz),(mx,.866,mz),.037)
        line(glaze,.0065,*[(mx+s*(.035+.032*sin(t)),.837+.028*cos(t),mz)
                           for t in np.linspace(0,pi,9)])
        for side in (-1,1):
            zz = z+side*.159
            line(brass,.004,(x+s*.094,.788,zz),(x-s*.048,.79,zz))
            if side == s:
                c.box(brass,(x-s*.063,.791,zz),(.058,.008,.012))
            else:
                soft(brass,(x-s*.071,.796,zz),(.054,.014,.026),.98,n=6,rings=3)
    turn(mat('Clay','ad5735',rough=.68),8.35,.777,-5.30,
         [(.062,0),(.074,.006),(.083,.064),(.072,.11),(.036,.146),(.032,.198),
          (.027,.198),(.027,.14)])
    leaves(15,8.35,.909,-5.30,.106,.29,5)
    turn(ash,8.43,.777,-5.01,[(.076,0),(.081,.005),(.134,.053),(.136,.06),
                             (.132,.064),(.125,.06),(.081,.019),(.001,.019)])
    for i in range(5):
        a = i*2.4
        r = 0 if i==4 else .069
        soft(mat('Gold apples','eca631') if i%2 else mat('Ruddy apples','b74229'),
             (8.43+r*cos(a),.853 if i==4 else .843,-5.01+r*sin(a)),(.085,.083,.086),.89,n=6,rings=3)


def kitchen():
    palette()
    ridge = shell(6.45,11.25,-6.30,-1.40,0,False)
    for x,y,z,r in [(8.39,1.97,-5.14,.24),(9.50,2.25,-2.65,.15)]:
        pendant(x,y,z,ridge-.53*abs(z+3.85),r)
    rug = mat('Woven flax','b49672')
    stripe = mat('Fir green','28544b')
    block(rug,(8.39,.004,-5.215),(2.72,.008,1.68))
    for side in (-1,1):
        for dx,w in [(1.26,.031),(1.313,.012),(1.194,.01)]:
            block(stripe,(8.39+dx*side,.008,-5.215),(w,.002,1.68))
    c.box(pine,(8.39,.746,-5.14),(1.48,.058,.82),radius=.013)
    for x in (7.8,8.98):
        for z in (-5.44,-4.84):
            block(cedar,(x,.363,z),(.078,.71,.078))
        block(cedar,(x,.646,-5.14),(.066,.145,.594))
    block(cedar,(8.39,.644,-5.14),(1.18,.149,.078))
    moss = mat('Lagoon velvet','517369')
    for s in (-1,1):
        x = 8.39+s*.98
        for dx in (-.17,.17):
            for dz in (-.17,.17):
                tube(cedar,(x+dx,.008,-5.14+dz),(x+dx*.84,.44,-5.14+dz*.84),.018,.025)
        c.box(cedar,(x,.44,-5.14),(.44,.053,.445))
        c.box(moss,(x-s*.012,.482,-5.14),(.379,.061,.419),radius=.025)
        for i in range(5):
            z = -5.14+(i-2)*.083
            tube(cedar,(x+s*.195,.46,z),(x+s*.232,.83,z),.014)
        c.box(cedar,(x+s*.231,.823,-5.14),(.052,.126,.455),radius=.02)
    block(cedar,(8.39,.209,-5.913),(1.54,.418,.46))
    c.box(moss,(8.39,.451,-5.913),(1.54,.076,.46),radius=.029)
    for i,m in enumerate([mat('Twill rust','b5633c'),mat('Twill ivory','ecd7ad'),moss]):
        soft(m,(7.90+i*.49,.659,-6.005),(.467,.387,.18),.45,tilt=-.21,n=9,rings=4)
    tableware()
    # Timber ledge below the south glazing, pots of fresh herbs and cookbooks.
    block(pine,(8.56,.425,-1.647),(3.36,.051,.23))
    for i in range(3):
        x = 7.23+i*.246
        turn(mat('Earthenware','ad6745'),x,.451,-1.65,
             [(.057,0),(.076,.124),(.085,.13),(.085,.151),(.07,.151),(.065,.124)])
        tube(larch,(x,.571,-1.65),(x,.59,-1.65),.069)
        leaves(90+i,x,.583,-1.65,.084,.162+.061*i,5)
    for i,m in enumerate([stripe,cedar,c.white()]):
        block(m,(9.558,.466+i*.031,-1.661),(.276-i*.019,.03,.175))
        block(ash,(9.558,.466+i*.031,-1.652),(.277-i*.019,.023,.163))
    # Two linen blinds are kept high enough for the walk back from the garden.
    for z,side,x,width in [(-1.54,-1,8.56,3.26),(-6.16,1,8.46,3.04)]:
        for xx in (x-width/2-.034,x+width/2+.034):
            block(brass,(xx,2.411,z+side*.079),(.023,.084,.162))
        linen = mat('Undyed linen','e1c797')
        tube(linen,(x-width/2,2.417,z+side*.109),(x+width/2,2.417,z+side*.109),.066)
        tube(brass,(x-width/2-.056,2.417,z+side*.109),(x+width/2+.056,2.417,z+side*.109),.023)
        drop = .16 if side < 0 else .088
        block(linen,(x,2.417-drop/2,z+side*.172),(width,drop,.007))
        block(pine,(x,2.417-drop,z+side*.172),(width,.018,.017))
        line(brass,.003,(x+width/2-.07,2.417-drop,z+side*.172),
             (x+width/2-.07,1.837,z+side*.172))
        tube(cedar,(x+width/2-.07,1.786,z+side*.172),(x+width/2-.07,1.855,z+side*.172),.016,.009)
    c.finish('house/cookhouse')


def stove(ridge):
    x,z = -5.955,-13.51
    stone = mat('Soapstone','697473',tex='interior-stone.jpg')
    charcoal = mat('Charcoal', '3a3834', rough=.95)
    trivet = mat('Blacked iron','393834',metal=.47,rough=.58)
    coal = mat('Coals','ec5125',emit=[.94,.085,.014])
    flame = mat('Flame','ffb831',emit=[1,.47,.074])
    block(stone,(x,-.086,z),(.85,.068,.9))
    for j in range(4):
        for i in range(3):
            block(stone,(-5.465,.088+j*.331,z-.3+i*.3),(.042,.326,.298))
    # Fire window faces the bench; inset door, lower vents and an ash pan.
    block(trivet,(x,.324,z),(.567,.72,.624))
    for h in (.014,.588):
        c.box(slate,(x,h,z),(.609,.051,.653),radius=.017)
    for i in range(9):
        block(slate,(x-.24+i*.06,.313,z+.313),(.012,.542,.031))
    block(slate,(x-.292,.316,z),(.049,.412,.466))
    block(charcoal,(x-.318,.321,z),(.012,.32,.399))
    block(coal,(x-.325,.304,z),(.007,.187,.321))
    rng = random.Random(147)
    for n in range(8):
        zz = z-.141+n*.041
        height = rng.uniform(.097,.245)
        soft(flame,(x-.333,.208+height*.5,zz),(.012,height,.05),1,n=5,rings=2)
    for i in range(5):
        block(slate,(x-.345,.313,z-.143+i*.071),(.013,.319,.011))
    for y in (.212,.442):
        block(slate,(x-.344,y,z),(.014,.019,.397))
    line(brass,.011,(x-.316,.259,z+.218),(x-.366,.259,z+.218),
         (x-.366,.391,z+.218),(x-.316,.391,z+.218))
    for i in range(7):
        block(slate,(x-.288,.067,z-.147+i*.049),(.014,.044,.023))

    # A packed bed of irregular stones inside the slotted guard.
    for i in range(3):
        for s in (-1,1):
            block(slate,(x+s*.289,.657+i*.071,z),(.018,.021,.633))
            block(slate,(x,.657+i*.071,z+s*.313),(.593,.021,.022))
            block(slate,(x+s*.281,.701,z+.303),(.019,.206,.021))
            block(slate,(x+s*.281,.701,z-.303),(.019,.206,.021))
    for i in range(5):
        for j in range(5):
            xx,zz = x+(i-2)*.103, z+(j-2)*.117
            if (xx-x)**2+(zz-z)**2 < .013:
                continue
            soft(rng.choice((charcoal,stone,trivet)),(xx,rng.uniform(.741,.789),zz),
                 (rng.uniform(.116,.153),rng.uniform(.117,.163),.139),
                 .82,tilt=rng.uniform(-1,1),yaw=rng.uniform(-1,1),n=5,rings=2)
    # Insulated flue with storm collar, roof flashing and raised rain cap.
    tube(slate,(x,.626,z),(x,ridge+.575,z),.106)
    for y in (.839,1.64,2.4,ridge+.4):
        tube(trivet,(x,y-.026,z),(x,y+.026,z),.117)
    tube(slate,(x,2.448,z),(x,2.505,z),.219)
    block(roof,(x,ridge-.32,z),(.566,.036,.669),atan(.53))
    tube(roof,(x,ridge-.49,z),(x,ridge-.039,z),.201,.13)
    for s in (-1,1):
        block(roof,(x+s*.115,ridge+.57,z),(.014,.127,.019))
    tube(roof,(x,ridge+.625,z),(x,ridge+.712,z),.241,.038)


def hanging_towel():
    """Gather a woven towel at its loop, with a loose lower hem and two stripes."""
    green = mat('Lagoon velvet','6d9892')
    linen = mat('Twill ivory','f4ecd8')
    line(linen,.005,(-8.238,1.617,-12.463),(-8.232,1.684,-12.445),
         (-8.232,1.689,-12.418),(-8.238,1.617,-12.396))
    u,t = np.meshgrid(np.linspace(-1,1,39),np.linspace(0,1,49))
    fold = 9.5*u+.38*np.sin(t*5+u*.88)
    width = .034+.126*(1-np.exp(-3.2*t))
    x = -8.231-.017*t+(.013+.014*t)*np.sin(fold)+.005*np.sin(2*fold)
    y = 1.634-.769*t-.064*t*u*u+.035*t*u+.009*t*np.cos(fold)
    z = -12.43+u*width+.006*np.sin(t*6)
    cloth = np.stack((x,y,z),axis=-1)
    uv = np.stack((u*.17,t*.78),axis=-1)
    normal = d.unit(np.cross(np.gradient(cloth,axis=1),np.gradient(cloth,axis=0)))
    for a,b,m in [(0,40,green),(40,42,linen),(42,43,green),(43,44,linen),(44,48,green)]:
        rows = slice(a,b+1)
        d.grid(m,cloth[rows],uv[rows],normal[rows])


def banya_details():
    # Slatted bench fronts set back into the shadow of each board overhang.
    for h,z,rows in [(.008,-13.898,3),(.395,-14.202,3)]:
        for i in range(rows):
            block(cedar,(-8.55,h+i*.111,z),(3.775,.094,.035))
    # Dark joints in the aspen lining. Keep the apron below the glazing.
    for i in range(10):
        h = -.014+i*.113
        block(cedar,(-7.95,h,-14.656),(5.014,.005,.009))
    for i in range(22):
        block(cedar,(-9.445,.029+i*.11,-13.164),(2.024,.005,.009))
    # Slotted backrests below the woodland strip window and shielded sauna lamp.
    for h in (.906,1.015,1.124):
        block(ash,(-8.57,h,-14.593),(3.674,.093,.041))
    for x in (-10.24,-9.17,-7.95,-6.91):
        block(cedar,(x,1.002,-14.631),(.051,.33,.06))
    block(amber,(-8.55,.719,-14.075),(3.674,.014,.017))
    # Light is centred on the pier between the window and the heater.
    block(cedar,(-7.715,1.72,-14.596),(.256,.496,.118))
    block(amber,(-7.715,1.72,-14.485),(.176,.423,.103))
    for i in range(7):
        block(ash,(-7.715,1.524+i*.065,-14.421),(.241,.031,.023))
    for s in (-1,1):
        block(ash,(-7.715+s*.111,1.72,-14.478),(.022,.46,.122))
    # Hooped larch bucket and ladle on the return of the lower bench.
    x,z = -10.077,-13.40
    turn(cedar,x,.366,z,[(.12,0),(.143,.24),(.131,.24),(.109,.015),(.001,.015)])
    for h in (.411,.558):
        r = .124+(h-.366)*.098
        turn(slate,x,h,z,[(r,-.012),(r,.012)])
    for side in (-1,1):
        block(pine,(x+side*.124,.535,z),(.024,.319,.068))
    tube(ash,(x-.132,.677,z),(x+.132,.677,z),.017)
    turn(ash,x+.196,.377,z+.029,[(.027,0),(.051,.022),(.056,.05),(.048,.05),(.041,.025),(.002,.011)])
    tube(ash,(x+.231,.414,z+.029),(x+.388,.619,z+.097),.011,.017)
    # Dried birch venik on a brass hook on the short west wall.
    line(brass,.008,(-9.26,1.802,-13.16),(-9.26,1.802,-13.249),(-9.26,1.833,-13.249))
    line(cedar,.005,(-9.285,1.705,-13.237),(-9.26,1.815,-13.23),(-9.235,1.705,-13.237))
    tube(cedar,(-9.26,1.71,-13.247),(-9.26,1.513,-13.247),.021,.031)
    for y in (1.677,1.566):
        tube(pine,(-9.26,y,-13.247),(-9.26,y+.011,-13.247),.032)
    leaves(17,-9.26,1.544,-13.247,.167,-.423,17,True)
    # Bath linens on the bench, pegs either side of the bathroom door.
    for j in range(3):
        h = .378+j*.077
        towel = mat('Twill ivory','f4ecd8') if j != 1 else mat('Lagoon velvet','6d9892')
        soft(towel,(-7.29,h,-10.558),(.447,.082,.281),.37,n=8,rings=3)
    for i in range(3):
        z = -12.43+.195*i
        tube(cedar,(-8.31,1.656,z),(-8.206,1.683,z),.014,.021)
        tube(brass,(-8.217,1.68,z),(-8.197,1.688,z),.03)
    hanging_towel()
    # Analogue hygrometer next to the heater, readable from the upper bench.
    tube(brass,(-6.116,1.514,-12.741),(-6.116,1.514,-12.78),.112)
    tube(c.white(),(-6.116,1.514,-12.776),(-6.116,1.514,-12.783),.103)
    for a in np.linspace(-2.16,2.16,15):
        mark = (-6.116+.089*sin(a),1.514+.089*cos(a),-12.786)
        block(slate,mark,(.007,.007,.004))
    line(larch,.004,(-6.116,1.514,-12.79),(-6.167,1.561,-12.79))
    tube(brass,(-6.116,1.514,-12.785),(-6.116,1.514,-12.797),.012)
    # Door mats sit below the moving leaves.
    block(mat('Sisal','c5ad86'),(-5.931,-.116,-11.48),(.82,.008,1.39))


def sauna():
    palette()
    ridge = shell(-10.6,-5.3,-14.8,-10.2,-.12,True)
    wall('x',-8.37,-13.04,-10.34,-.12,2.49,[(-11.33,1.02,0,2.12,0)],thickness=.12)
    wall('z',-13.10,-10.46,-8.31,-.12,2.49,[],thickness=.12)
    wall('z',-12.68,-8.31,-5.44,-.12,2.49,[(-7.20,1.02,0,2.12,0)],thickness=.12)
    for x,z in [(-6.89,-11.57),(-9.45,-11.96)]:
        pendant(x,2.18,z,2.49,.148)
    for left,right,z,y,n in [(-10.44,-6.66,-14.64,.77,5),
                            (-10.44,-6.66,-14.14,.341,3),
                            (-10.44,-9.6,-13.84,.341,6),
                            (-7.6,-6.34,-10.75,.315,4)]:
        for i in range(n):
            c.box(ash,((left+right)/2,y,z+.05+i*.1),(right-left,.048,.091),radius=.007)
        for x in np.linspace(left+.08,right-.08,4):
            block(cedar,(x,y-.067,z+n*.05),(.068,.086,n*.097))
            for dz in (.061,n*.1-.061):
                block(cedar,(x,y*.5-.109,z+dz),(.06,y+.022,.06))
    stove(ridge)
    banya_details()
    c.finish('house/banya')


if __name__ == '__main__':
    kitchen()
    sauna()
    print(c.stats)
