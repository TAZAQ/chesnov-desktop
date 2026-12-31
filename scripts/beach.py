"""Bake the beach props against lake.py's sand profile. Run after lake.py."""
from math import cos, sin, radians, tau
import json

import numpy as np
from lake import c, f, mesh, place, terrain, trail
from cottage import box, quad, soft, tube

# One painted surface and one shared oak texture per model. The helpers use
# material keys while building. Convert those keys to vertex colours on export.
oak, teak, dark = 'wffcf96', 'we9aa71', 'w9d613e'
cream, iron, brass = 'fff3d4', '273334', 'daa15c'
blue, orange, teal = '155566', 'e36130', '2ca7a4'
items = []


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
    for wood in (True, False):
        verts, normals, uv, index, colors = [], [], [], [], []
        for key, (v, n, faces) in f.batches.items():
            tint = key[1]
            if tint.startswith('w') != wood:
                continue
            rgb = [(k/255)**2.2 for k in bytes.fromhex(tint.removeprefix('w'))]
            colors.extend([rgb]*len(v))
            index.extend(len(verts)+i for i, in faces)
            verts.extend(v)
            normals.extend(n)
            uv.extend(f.texcoords[key])
        if not index:
            continue
        p = np.array(verts, dtype=float)
        normals = np.array(normals)
        if upright:
            # Turn the deck towards the path, leaving 20 cm of the tail in the sand.
            p[:, 1], p[:, 2] = p[:, 2].copy()+1.38, .08-p[:, 1].copy()
            normals[:, 1], normals[:, 2] = normals[:, 2].copy(), -normals[:, 1].copy()
        elif boat or slope:
            if boat:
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
        finish = 'Varnished teak' if wood else 'Marine finish'
        mat = c.mat(finish, 'ffffff', 0., .54 if wood else .48,
                    'oak_veneer_01_diff_1k.jpg' if wood else None)
        place(mesh(finish, mat, index, POSITION=p, NORMAL=normals, TEXCOORD_0=uv, COLOR_0=colors))
        total += len(index)//3
    f.batches.clear()
    f.texcoords.clear()
    f.save('nature/'+name)
    item(name, 'nature/'+name, [x, y, -d], yaw, size, surface=surface)
    print(name, total, 'triangles,', len(f.doc['nodes']), 'draws, at', items[-1]['at'])
    return y


def oar(x, y, angle, paddle=False):
    def at(z):
        if paddle:
            return x+sin(angle)*z, y+.061*(z+1), cos(angle)*z-.354
        return x+sin(angle)*z, y, cos(angle)*z
    tube(iron if paddle else oak, at(-.98), at(.67), .018, n=8)
    tube(iron, at(-.24), at(-.09), .022, n=7)
    if paddle:
        tube(iron, (at(-.98)[0]-.058,y,at(-.98)[2]),(at(-.98)[0]+.058,y,at(-.98)[2]),.019,n=8)
    else:
        tube(teak,at(-1.01),at(-.85),.022,n=8)
    # Squared, flared spoon blade with a contrasting tip.
    rows = [(.51,.019),(.73,.092),(.92,.094),(.97,.078)] if paddle else [
            (.51,.018),(.67,.056),(.97,.07),(1.04,.061)]
    def edge(z, w):
        u,v,t = at(z)
        return u+w*cos(angle),v,t-w*sin(angle)
    for (a,w),(b,r) in zip(rows,rows[1:]):
        quad((orange if paddle else teak) if b<.97 else blue,
             edge(a,-w),edge(b,-r),edge(b,r),edge(a,w))
    tube(iron if paddle else teak, at(.52),at(.91),.018,.005,n=6)


def skiff(paint):
    # Sections from transom to stem. The inside turns back under the gunwale.
    sections = [(-1.87,.39,.52),(-1.52,.51,.49),(-1.02,.61,.466),
                (-.42,.665,.453),(.22,.671,.46),(.81,.59,.488),
                (1.29,.43,.534),(1.64,.225,.609),(1.92,.025,.707)]
    def section(row, sign):
        z,r,h = row
        # Recess the inner lining so it never shares a depth with the paint.
        inset = .048 if z == sections[0][0] else -.02 if z == sections[-1][0] else 0
        outer = [(.57,0),(.81,.15),(.95,h-.121),(.98,h-.079),(1,h-.031),(1.035,h)]
        inner = [(.91,h),(.90,h-.051),(.735,.183),(.55,.126)]
        return ([(sign*r*m,y,z) for m,y in outer] +
                [(sign*r*m,y,z+inset) for m,y in inner])
    for side in (-1,1):
        for a,b in zip(sections,sections[1:]):
            p,q=section(a,side),section(b,side)
            for i,mat in enumerate((blue,paint,cream,paint,teak,oak,teak,'c6bda2',dark)):
                corners = [p[i],p[i+1],q[i+1],q[i]]
                quad(mat,*(corners if side>0 else corners[::-1]),uv=(0,0,.1,b[0]-a[0]))
    for a,b in zip(sections,sections[1:]):
        p,q=section(a,1),section(b,1)
        u,v=section(a,-1),section(b,-1)
        quad(dark,u[9],v[9],q[9],p[9])
        quad(blue,u[0],p[0],q[0],v[0])
    for row in (sections[0],sections[-1]):
        p,q=section(row,-1),section(row,1)
        for i,mat in enumerate((paint,paint,cream,paint,teak)):
            corners = [p[i],p[i+1],q[i+1],q[i]]
            quad(mat,*(corners if row[0]<0 else corners[::-1]))
        for i in range(6,9):
            corners = [p[i],p[i+1],q[i+1],q[i]]
            quad(teak,*(corners if row[0]<0 else corners[::-1]))
    for j in range(-2,3):
        length=2.79-.19*abs(j)
        box(teak if j%2 else oak,(j*.124,.14,-.146),(.116,.025,length))
    for z,w in [(-1.35,.919),(-.12,1.108),(.99,.88)]:
        for u in (-.069,.069):
            box(oak,(0,.361,z+u),(w,.042,.131))
        for sign in (-1,1):
            box(dark,(sign*w*.43,.255,z),(.047,.189,.204))
    # Foredeck and stern knees, with a pair of bronze oarlocks.
    for a,b in zip(sections[-3:],sections[-2:]):
        quad(teak,section(a,-1)[6],section(b,-1)[6],section(b,1)[6],section(a,1)[6])
    for side in (-1,1):
        box(brass,(side*.637,.476,.16),(.067,.043,.099))
        for z in (.122,.198):
            tube(brass,(side*.637,.49,z),(side*.637,.555,z),.011,n=6)
    box(teak,(0,.514,-1.84),(.79,.031,.087))
    # Bronze mooring cleat, a coil of painter and two brass transom plates.
    for sign in (-1,1):
        box(brass,(sign*.335,.502,-1.873),(.042,.065,.016))
        box(brass,(sign*.031,.585,1.48),(.022,.067,.028))
    tube(brass,(-.103,.62,1.48),(.103,.62,1.48),.013,n=7)
    for j in range(3):
        y=.164+j*.02
        points=[(.152*cos(i*tau/16),y,-.574+.168*sin(i*tau/16)) for i in range(17)]
        c.line('ddbc89',.013,*points,n=5)
    oar(-.15,.407,.115)
    oar(.152,.408,3.04)


def sup(_):
    # Raised nose, perimeter rail and inset traction pad.
    sections=[(-1.58,.16),(-1.52,.29),(-1.34,.349),(-1.02,.39),(-.72,.40),
              (-.44,.408),(-.3,.41),(.2,.409),(.49,.39),(.56,.385),(.65,.377),
              (.99,.32),(1.27,.246),(1.48,.142),(1.56,.058),(1.58,.006)]
    for sign in (-1,1):
        def row(s):
            z,r=s
            h=.139+.17*max(0,z-.9)**2
            return [(sign*r*u,h-v,z) for u,v in [(0,0),(.79,0),(.93,.004),
                      (1,.039),(1,.10),(.91,.135),(0,.14)]]
        for j,(a,b) in enumerate(zip(sections,sections[1:])):
            p,q=row(a),row(b)
            pad = (blue if j in (2,3,6,7) else teal) if 2<=j<=7 else cream
            if j in (5,9):
                pad=orange
            for i,mat in enumerate((pad,cream,orange,teal,blue,blue)):
                corners=[p[i],q[i],q[i+1],p[i+1]]
                quad(mat,*(corners if sign>0 else corners[::-1]))
        for s in (sections[0],sections[-1]):
            p=row(s)
            quad(teal,p[0],p[3],p[4],p[6])
    for sign in (-1,1):
        for z in (.7,.93,1.16):
            tube(iron,(sign*.204,.137,z),(sign*.204,.153,z),.025,n=7)
            if z<1.1:
                tube(iron,(sign*.204,.153,z),(-sign*.204,.155,z+.23),.007,n=5)
    # Split carry handle and the short skeg on the back of the tail.
    for z in (-.16,-.01):
        box(iron,(0,.154,z),(.046,.032,.031))
    box(iron,(0,.176,-.085),(.038,.016,.165))
    box(iron,(0,-.01,-1.03),(.052,.026,.29))
    for sign in (-1,1):
        x=.009*sign
        quad(iron,(x,-.01,-1.15),(x,-.19,-1.24),(x,-.17,-1.168),(x,-.01,-.92))
    quad(iron,(-.009,-.01,-.92),(.009,-.01,-.92),(.009,-.17,-1.168),(-.009,-.17,-1.168))
    quad(iron,(-.009,-.01,-1.15),(.009,-.01,-1.15),(.009,-.19,-1.24),(-.009,-.19,-1.24))
    oar(.238,.164,2.964,True)


def mattress(_):
    soft('0d6b7c',(0,.063,0),(.94,.126,1.95),.21,n=16,rings=6)
    for j in range(-3,4):
        soft('43bcc5' if j%2 else '24a5b1',(j*.128,.115,.162),(.144,.123,1.59),.48,n=10,rings=4)
    soft('4fbfbe',(0,.136,-.625),(.90,.204,.54),.49,n=14,rings=6)
    tube(cream,(.34,.201,-.64),(.34,.244,-.64),.034,.024,n=9)
    tube(teal,(.34,.239,-.64),(.34,.25,-.64),.018,n=8)



def chair(sand):
    # The foot points towards the lake. Both upholstered panels turn around
    # the same pivot as their support rails.
    tilt = .55
    def back(x,y,z):
        return f.add((0,.285,-.224), c.rot((x,y,z),tilt=tilt))
    for sign in (-1,1):
        x=.347*sign
        box(teak,(x,.255,0),(.055,.078,1.94))
        for z in (-.79,.786):
            low=min(.171, sand(x,z)-.06)
            box(teak,(x,(.254+low)/2,z),(.068,.254-low,.074))
            box(dark,(x,.20,z),(.072,.019,.079))
        box(oak,back(x,0,-.415),(.047,.063,.844),tilt=tilt)
        tube(brass,(x,.28,-.225),(x+sign*.036,.28,-.225),.039,n=12)
        tube(teak,(x,.27,-.88),back(x,0,-.514),.022,n=8)
    for z in (-.79,.786):
        box(dark,(0,.211,z),(.688,.054,.047))
    for i in range(10):
        box(oak,(0,.262,-.187+i*.123),(.68,.038,.108))
    for i in range(7):
        box(oak,back(0,0,-.078-i*.122),(.68,.04,.109),tilt=tilt)
    def canvas(at,length,angle):
        soft(cream,at(0,.067,0),(.662,.092,length),.21,tilt=angle,n=20)
        for j in range(-4,5):
            x=j*.069
            a,b=.018,length/2-.022
            quad(blue if abs(j)<4 else '38777e',at(x-a,.114,-b),at(x-a,.114,b),
                 at(x+a,.114,b),at(x+a,.114,-b))
    canvas(lambda x,y,z:(x,.278+y,.382+z),1.176,0)
    canvas(lambda x,y,z:back(x,y,z-.46),.789,tilt)
    soft('ffecc9',back(0,.159,-.687),(.558,.112,.253),.44,tilt=tilt,n=18)
    for x in (-.196,.196):
        box(teal,back(x,.161,-.69),(.036,.115,.267),tilt=tilt)


def table(sand):
    for i in range(7):
        box(oak,(0,.49,(i-3)*.086),(.601,.04,.08))
    for sign in (-1,1):
        x=sign*.228
        box(teak,(x,.444,0),(.046,.054,.549))
        for z in (-.212,.212):
            y=sand(x,z)-.037
            box(teak,(x,(.457+y)/2,z),(.047,.457-y,.049))
        box(dark,(0,.108,sign*.212),(.479,.04,.037))
    for i in range(5):
        box(oak,((i-2)*.08,.14,0),(.073,.026,.477))


def post(sand):
    low=min(sand(.09,.09),sand(-.09,-.09))-.18
    box(teak,(0,(low+.76)/2,0),(.174,.76-low,.174))
    for y in (.16,.654):
        box(iron,(0,y,0),(.187,.055,.187))
        for x,z in [(0,1),(1,0),(0,-1),(-1,0)]:
            tube(brass,(x*.093,y,z*.093),(x*.099,y,z*.099),.012,n=7)
    box(dark,(0,.716,0),(.243,.056,.243))
    box(oak,(0,.76,0),(.307,.04,.307))


if __name__ == '__main__':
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
    (c.root/'beach.json').write_text('[\n  '+',\n  '.join(rows)+'\n]\n',encoding='utf8')
