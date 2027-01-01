"""Furniture, desk accessories and shared modelling helpers for the site.
Run after furniture.py. Requires Python 3, NumPy and Pillow. Units are metres, Y up.
"""
import math
from math import sin,cos,pi,tau,sqrt
import numpy as np
from PIL import Image,ImageDraw,ImageFont
import furniture as f

root=f.ROOT.parent
f.ROOT=root
X,Y,Z=f.X,f.Y,f.Z
stats={}
def begin():
    f.doc=dict(asset=dict(version="2.0",generator="Chesnov cottage"),scene=0,
               scenes=[dict(nodes=[])],materials=[],nodes=[],meshes=[],accessors=[],bufferViews=[])
    f.blob=bytearray()
    f.node="Joinery"
    palette.clear()
palette={}
def mat(name,col,metal=0,rough=.52,tex=None,emit=None,alpha=1):
    if name in palette:return palette[name]
    rgb=[(int(col[i:i+2],16)/255)**2.2 for i in [0,2,4]]
    idx=f.material(name,rgb,metal,rough)
    m=f.doc['materials'][idx]
    if tex:
        images=f.doc.setdefault("images",[])
        textures=f.doc.setdefault("textures",[])
        m["pbrMetallicRoughness"]["baseColorTexture"]=dict(index=len(textures))
        textures.append(dict(source=len(images)))
        images.append(dict(uri='../textures/'+tex))
    if emit:m['emissiveFactor']=emit
    if alpha<1:
        m['alphaMode']="BLEND"
        m["pbrMetallicRoughness"]["baseColorFactor"][3]=alpha
    palette[name]=idx
    return idx
def wood():return mat("Walnut","966446",0,.52,"oak_veneer_01_diff_1k.jpg")
def white():return mat("Ivory ceramic","faf9f2",0,.25)
def black():return mat("Powder graphite","23282d",.35,.32)
def trim():return mat("Champagne brass","d6a467",.73,.3)
def steel():return mat("Brushed steel","c0c6c7",.72,.26)
def glass():return mat("Glass panes","d5e8ed",0,.1,alpha=.09)
def finish(name):
    stats[name]=sum(len(g[2])//3 for g in f.batches.values())
    f.save(name)
def quad(m,a,b,c,d,uv=(0,0,1,1),normal=None):
    v,n,idx=f.batches[f.node,m]
    k=len(v)
    v.extend((a,b,c,d))
    n.extend([normal or f.unit(f.cross(f.add(b,a,-1),f.add(d,a,-1)))]*4)
    idx.extend((k+j,) for j in (0,1,2,0,2,3))
    u,t,x,y=uv
    f.texcoords[f.node,m].extend(((u,y),(x,y),(x,t),(u,t)))
def rot(p,yaw=0,tilt=0,roll=0):
    x,y,z=p
    x,y=x*cos(roll)-y*sin(roll),x*sin(roll)+y*cos(roll)
    y,z=y*cos(tilt)-z*sin(tilt),z*cos(tilt)+y*sin(tilt)
    return x*cos(yaw)+z*sin(yaw),y,z*cos(yaw)-x*sin(yaw)
def box(m,p,s,yaw=0,tilt=0,roll=0):
    w,h,d=s
    def at(x,y,z):
        return f.add(p,rot((x*w*.5,y*h*.5,z*d*.5),yaw,tilt,roll))
    for sign in (-1,1):
        a,b,c,e=[at(sign*x,y,sign) for x,y in [(-1,-1),(1,-1),(1,1),(-1,1)]]
        quad(m,a,b,c,e,(0,0,w,h))
        a,b,c,e=[at(sign,y,-sign*z) for z,y in [(-1,-1),(1,-1),(1,1),(-1,1)]]
        quad(m,a,b,c,e,(0,0,d,h))
        a,b,c,e=[at(x,sign,-sign*z) for x,z in [(-1,-1),(1,-1),(1,1),(-1,1)]]
        quad(m,a,b,c,e,(0,0,w,d))
def tube(m,a,b,r,end=None,n=9):
    delta=f.add(b,a,-1)
    axis=f.unit(delta)
    x=f.unit(f.cross(axis,X if abs(axis[0])<.9 else Z))
    y=f.cross(axis,x)
    v,norm,idx=f.batches[f.node,m]
    k=len(v)
    for i in range(n):
        rad=i*tau/n
        unit=f.add(tuple(cos(rad)*t for t in x),y,sin(rad))
        v.extend((f.add(a,unit,r),f.add(b,unit,end if end!=None else r)))
        norm.extend((unit,unit))
        f.texcoords[f.node,m].extend(((i/n,0),(i/n,1)))
        j=k+2*i
        e=k+2*((i+1)%n)
        idx.extend((t,) for t in (j,e,e+1,j,e+1,j+1))
        if i and i<n-1:idx.extend((t,) for t in (k,e,j,k+1,j+1,e+1))
def line(m,r,*pts,n=7):
    for a,b in zip(pts,pts[1:]): tube(m,a,b,r,n=n)
def soft(m,p,s,e=.36,tilt=0,n=12,rings=6,yaw=0):
    v,normal,idx=f.batches[f.node,m]
    def power(x,a): return math.copysign(abs(x)**a,x)
    for j in range(rings+1):
        a=pi*(j/rings-.5)
        for i in range(n+1):
            t=-tau*i/n
            u=(cos(t)*cos(a),sin(a),sin(t)*cos(a))
            pos=rot(tuple(power(x,e)*r*.5 for x,r in zip(u,s)),yaw,tilt)
            norm=f.unit(tuple(power(x,2-e)/r for x,r in zip(u,s)))
            normal.append(rot(norm,yaw,tilt))
            k=len(v)
            v.append(f.add(p,pos))
            f.texcoords[f.node,m].append((i/n,j/rings))
            if i and j:idx.extend((t,) for t in (k-n-2,k-n-1,k,k-n-2,k,k-1))
def label(m,x,y,z,w,h,uv=(0,0,1,1),yaw=0,tilt=0):
    pts=[f.add((x,y,z),rot((a*w*.5,b*h*.5,0),yaw,tilt)) for a,b in ((-1,-1),(1,-1),(1,1),(-1,1))]
    quad(m,*pts,uv)
def font(size,bold=False):
    for p in (("C:/Windows/Fonts/arialbd.ttf" if bold else "C:/Windows/Fonts/arial.ttf"),"DejaVuSans.ttf"):
        try:return ImageFont.truetype(p,size)
        except OSError:pass
    return ImageFont.load_default(size)
def atlas(name,labels):
    im=Image.new("RGB",(512,128*len(labels)))
    dr=ImageDraw.Draw(im)
    for i,(fg,bg,text,small) in enumerate(labels):
        y=i*128
        dr.rectangle((0,y,512,y+128),bg)
        dr.line((22,y+8,488,y+8),fg,3)
        dr.line((22,y+119,488,y+119),fg,2)
        dr.text((256,y+48),text,font=font(min(62,int(700/len(text))),True),fill=fg,anchor="mm")
        dr.text((256,y+94),small,font=font(24),fill=fg,anchor="mm")
    im.save(root/'textures'/name,quality=95,subsampling=0)
def patch(i,count):return (0,(i+.012)/count,1,(i+.988)/count)
def raw(name):
    f.doc,f.blob=f.read(name)
    return f.doc
def data(i):
    d=f.doc
    a=d['accessors'][i]
    view=d['bufferViews'][a['bufferView']]
    return np.frombuffer(f.blob,dtype={5126:'<f4',5125:'<u4',5123:'<u2'}[a['componentType']],count=a['count']*{'VEC3':3,'VEC2':2,'SCALAR':1,'VEC4':4}[a['type']],offset=view.get('byteOffset',0)+a.get('byteOffset',0)).reshape(a['count'],-1)
def prim(i):return f.doc['meshes'][i]['primitives'][0]
def vertices(i):return data(prim(i)['attributes']['POSITION'])
def bounds(i):
    v=vertices(i)
    f.doc['accessors'][prim(i)['attributes']['POSITION']].update(min=v.min(0).tolist(),max=v.max(0).tolist())


def retrofit():
    d=raw("furniture/desk")
    d['nodes'][9]['children']=[0,4]
    f.save("furniture/desk")
    refit_rug()
    refit_bed()


def refit_rug():
    d=raw("furniture/rug")
    if not d['asset'].setdefault('extras',{}).get('short'):
        d['asset']['extras']['short']=True
        for i in (0,1):
            vertices(i)[:,2]*=3.32/4.22
            bounds(i)
    # Room::floor measures both edges from the layout centre. Shortening
    # the original scan also moves its centre in the old studio frame.
    frame = d["nodes"][d["scenes"][0]["nodes"][0]]
    assert frame["name"] == "Local frame"
    z = vertices(0)[:, 2]
    frame["translation"][2] = -(float(z.min()) + float(z.max())) / 2
    f.save("furniture/rug")


def refit_bed():
    # Trim the top faces of the two end rails between the long sides. The
    # bevels have their own vertices and keep the original outer silhouette.
    d = raw("furniture/bed")
    assert d["meshes"][0]["name"] == "Walnut bedstead"
    attributes = prim(0)["attributes"]
    uv = data(attributes["TEXCOORD_0"])
    x, y, z = vertices(0).T
    top = (abs(y-.4165) < 1e-6) & (data(attributes["NORMAL"])[:, 1] > .999)
    edges = np.unique(z[top])
    assert len(edges) == 6 and top.sum() == 16
    sides = top & ((z == edges[0]) | (z == edges[-1]))
    _, left, right, _ = np.unique(x[sides])
    for edge in edges[1:-1]:
        i, j = np.flatnonzero(top & (z == edge))
        if x[i] > x[j]:
            i, j = j, i
        assert x[i] <= left < right <= x[j]
        # Preserve the grain's pitch and phase over the surviving span.
        slope = (uv[j]-uv[i]) / (x[j]-x[i])
        uv[i] += (left-x[i])*slope
        uv[j] += (right-x[j])*slope
        x[i], x[j] = left, right
    f.save("furniture/bed")


def sofa():
    begin()
    sea=mat("Lagoon velvet","447069",0,.91)
    stitch=mat("Sea piping","689087",0,.86)
    for x in [-1,1]:
        for z in [-.33,.33]: tube(wood(),(x,0,z),(x*.976,.17,z*.91),.033,.043)
        soft(sea,(x*1.058,.416,0),(.185,.48,.95),.27)
    box(wood(),(0,.167,0),(2.224,.117,.88))
    soft(sea,(0,.268,0),(2.26,.205,.924),.22)
    soft(sea,(0,.578,-.401),(2.222,.69,.19),.25,-.094)
    for i in [-1,0,1]:
        x=i*.636
        soft(sea,(x,.39,.069),(.642,.148,.824),.29,n=16)
        soft(sea,(x,.713,-.273),(.646,.58,.208),.32,-.17,n=16)
        line(stitch,.003,(x-.287,.415,.482),(x+.288,.415,.482))
    finish('furniture/sofa')
    for name,c in [('rust','cb8146'),('ivory','e5d7bc')]:
        begin()
        soft(mat("Twill "+name,c,0,.92),(0,.207,0),(.38,.435,.169),.54,-.27,14,7)
        finish('props/pillow-'+name)


def lantern():
    begin()
    for i in [-1,1]:
        for j in [-1,1]:box(black(),(i*.106,.258,j*.106),(.015,.51,.015))
    for y in [.025,.495]:
        box(black(),(0,y,0),(.241,.05,.241))
        box(trim(),(0,y+.016,0),(.244,.009,.244))
    box(mat('Lantern diffuser','fff1cd',emit=[1,.56,.236]),(0,.26,0),(.177,.439,.177))
    line(trim(),.008,(-.072,.52,0),(-.072,.608,0),(.072,.608,0),(.072,.52,0))
    finish('props/hurricane')

def labels():
    atlas("pantry.jpg",[
        ("#fff0c7","#bd2723","NESCAFÉ","CLASSIC  •  100 g"),
        ("#f6df92","#304937","CEYLON","BLACK  TEA"),
        ("#55342a","#dfb47a","EARL GREY","BERGAMOT"),
        ("#163957","#dbe7eb","САХАР","РАФИНАД"),
        ("#ffeed1","#a83921","FOREST","LAGER  •  0.5 L"),
        ("#ffffff","#221f21","Cola","ZERO  SUGAR"),
        ("#d7f0ff","#171a20","12:08","C O N V E C T"),
        ("#ffffff","#333b45","RTX 4080","16GB  /  i9-11900  /  64GB  /  2.27TB"),
    ])
def print_at(i,x,y,z,w,h,yaw=0):
    label(mat("Label stock","ffffff",tex="pantry.jpg"),x,y,z,w,h,patch(i,8),yaw)

def work():
    begin()
    # 34" CH89, 1800R, chord just under 80 cm. UVs follow the arc.
    screen=mat('Desktop display','ffffff')
    def at(x,h,d=0):return x,.396+h,1.8-sqrt(1.8**2-x*x)+d
    for i in range(20):
        u,v=i/20,(i+1)/20
        a,b=[(t-.5)*.79722 for t in (u,v)]
        quad(screen,at(a,-.16686),at(b,-.16686),at(b,.16686),at(a,.16686),(u,0,v,1))
        x=(a+b)*.509
        box(black(),at(x,0,-.024),(.042,.364,.038),yaw=-x/1.8)
        box(steel(),at(x,-.176,-.002),(.041,.011,.006),yaw=-x/1.8)
    box(black(),(0,.387,-.057),(.213,.135,.064))
    tube(black(),(0,.026,-.074),(0,.394,-.074),.029,n=16)
    tube(steel(),(0,.045,-.074),(0,.057,-.074),.031,n=16)
    soft(black(),(0,.013,-.012),(.378,.026,.228),.19)
    finish('props/monitor')
    begin()
    # One atlas covers the entire key set including the number pad.
    im=Image.new("RGB",(1024,512),"white")
    dr=ImageDraw.Draw(im)
    keys=mat("Printed keycaps","ffffff",tex="keycaps.jpg")
    box(white(),(0,.008,0),(.446,.016,.143))
    box(steel(),(0,.017,0),(.441,.006,.136))
    rows=[
        "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Prt Scr Pause M1 M2 M3",
        "~ 1 2 3 4 5 6 7 8 9 0 - = Back:2 Ins Home PgUp Num / * -",
        "Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5 Del End PgDn 7 8 9 +",
        "Caps:1.75 A S D F G H J K L ; ' Enter:2.25 _:3 4 5 6 _",
        "Shift:2.25 Z X C V B N M , . ? Shift:2.75 _ ↑ _ 1 2 3 Ent",
        "Ctrl:1.25 Win:1.25 Alt:1.25 SPACE:6.25 Alt:1.25 Fn:1.25 Menu:1.25 Ctrl:1.25 ← ↓ → 0:2 . _"]
    colors=["#fffaf3","#138b93","#e75a2d"]
    caps=[white(),mat("Deep teal","138b93"),mat("Vermilion","e75a2d")]
    letters=dict(zip('QWERTYUIOP[]ASDFGHJKL;\'ZXCVBNM,.','ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮ'))
    for i,row in enumerate(rows):
        offset=0
        for j,key in enumerate(row.split()):
            t,_,k=key.partition(':')
            w=float(k or 1)
            if i==0 and j in [1,5,9]:offset+=.66667
            if round(offset)==15:offset+=.39
            if abs(offset-18.39)<.05:offset+=.35
            x=(offset+w/2-11.35)*.019
            offset+=w
            if t=="_":continue
            depth=2 if t in ['+','Ent'] else 1
            z=(i-2.25+(depth-1)/2)*.019-(.008 if i==0 else 0)
            c=int((w>1 and t!="SPACE") or t in ["Esc","F5","F6","F7","F8","Prt","Scr","Pause","Ins","Home","PgUp","Del","End","PgDn","↑","←","↓","→","Ent","+","-","*","/"])
            if t in ["W","A","S","D"] or (t=="Shift" and j==0):c=2
            box(caps[c],(x,.025,z),(w*.019-.001,.014,depth*.019-.001))
            u,v=j*44,i*80
            dr.rectangle((u,v,u+43,v+79),colors[c])
            ink="white" if c else "#224044"
            dr.text((u+21,v+32),t if t!='SPACE' else '',fill=ink,font=font(min(23,67//len(t)),True),anchor="mm")
            if t in letters:dr.text((u+32,v+58),letters[t],fill=ink,font=font(15),anchor="mm")
            label(keys,x,.03235,z,w*.019-.0025,depth*.019-.0025,((u+1)/1024,(v+1)/512,(u+43)/1024,(v+79)/512),tilt=-pi/2)
    im.save(root/'textures/keycaps.jpg',quality=97,subsampling=0)
    tube(steel(),(.168,.027,-.058),(.214,.027,-.058),.009,n=12)
    finish('props/keyboard')
    begin()
    led=mat("Lime strip","c8ff6d",emit=[.6,1,.21])
    soft(black(),(0,.017,0),(.069,.034,.127),.73,n=16)
    soft(white(),(0,.024,.021),(.067,.041,.086),.81,n=16)
    for s in [-1,1]:
        soft(white(),(.016*s,.027,-.029),(.026,.019,.063),.38,-.16)
        line(led,.0016,(0,.044,.022),(.02*s,.041,.009),(.033*s,.03,-.001))
    tube(black(),(-.004,.036,-.035),(.004,.036,-.035),.011,n=12)
    for z in [0,-.013]:box(black(),(0,.038,z),(.009,.005,.01))
    soft(led,(0,.004,.006),(.066,.005,.112),.67)
    finish('props/mouse')
    begin()
    # G435 resting flat, ear cushions towards the ceiling.
    blue=mat("Cloud blue","77cbe3",0,.66)
    pad=mat("White jersey","fffefa",0,.96)
    for i in range(16):
        t=pi*(i+.5)/16
        box(blue,(.082*cos(t),.037,-.011-.084*sin(t)),(.017,.039,.011),yaw=t-pi*.5)
        box(pad,(.079*cos(t),.035,-.011-.079*sin(t)),(.016,.03,.008),yaw=t-pi*.5)
    for s in [-1,1]:
        x=.066*s
        line(white(),.005,(.082*s,.047,-.012),(.086*s,.043,.039),(.075*s,.022,.061))
        soft(blue,(x,.018,.045),(.073,.035,.092),.66)
        soft(white(),(x,.035,.045),(.073,.013,.092),.58)
        soft(pad,(x,.049,.045),(.072,.028,.09),.82)
        soft(blue,(x,.058,.045),(.041,.011,.057),.9)
    finish('props/headset')
    begin()
    box(mat("Felt","38434b",0,.96),(0,.002,0),(.837,.004,.357))
    finish("props/mat")
    begin()
    # Pop Air envelope and a compact parts tray behind the clear side.
    x=-.739
    for h in [.275,.709]:box(white(),(x,h,0),(.215,.02,.4735))
    # Fit the upright panels between the covers and the sides between the end caps.
    box(white(),(x-.101,.492,-.0025),(.013,.414,.445))
    box(black(),(x,.492,-.231),(.215,.414,.012))
    box(white(),(x,.492,.228),(.215,.414,.016))
    box(mat("Panel","7fa7ab",0,.1,alpha=.19),(x+.104,.492,-.0025),(.005,.414,.445))
    for y in (.369,.546):
        tube(black(),(x,y,.235),(x,y,.239),.084,n=16)
        tube(steel(),(x,y,.238),(x,y,.241),.069,n=16)
        tube(black(),(x,y,.241),(x,y,.244),.054,n=16)
        tube(white(),(x,y,.244),(x,y,.247),.02)
    for i in range(-9,10):box(white(),(x+i*.01,.47,.248),(.003,.394,.004))
    box(black(),(x-.08,.49,-.043),(.022,.362,.309))
    box(white(),(x,.317,0),(.187,.092,.454))
    box(black(),(x,.429,-.045),(.158,.069,.343))
    print_at(7,x+.08,.43,-.049,.229,.057,pi/2)
    box(steel(),(x-.029,.566,-.094),(.085,.112,.111))
    tube(black(),(x+.016,.566,-.094),(x+.04,.566,-.094),.047,n=14)
    for i in range(4):box(white(),(x-.051,.561,.021+i*.017),(.036,.131,.009))
    # SSD on the PSU shroud, adjacent to the expansion card.
    box(steel(),(x+.032,.37,.17),(.093,.014,.069))
    for z in [-.165,.165]:
        box(steel(),(x,.246,z),(.265,.023,.047))
        for side in (-1,1):
            box(steel(),(x+.12*side,.49,z),(.018,.502,.041))
            box(black(),(x+.12*side,.728,z),(.067,.017,.087))
    box(white(),(-.34,.681,-.431),(.49,.071,.089))
    for i in range(4):
        a=-.512+i*.114
        tube(black(),(a,.68,-.387),(a,.68,-.381),.025,n=14)
        if i<2:tube(white(),(a,.68,-.381),(a,.68,-.337),.021,n=12)
        else:
            for s in [-1,1]:box(steel(),(a+s*.009,.68,-.38),(.005,.006,.002))
    box(white(),(-.8655,.683,-.356),(.629,.054,.062))
    line(black(),.009,(x,.317,-.232),(x,.317,-.305),(x,.631,-.311),(-.512,.68,-.337))
    line(steel(),.005,(x,.545,-.232),(x,.545,-.322),(x,.684,-.353))
    line(black(),.007,(-.398,.68,-.337),(-.398,.722,-.31))
    finish('house/rig')
    begin()
    for z in [-.428,-.295]:
        box(white(),(-4.463,.48,z),(.06,.127,.121))
        box(steel(),(-4.431,.48,z),(.012,.087,.089))
        box(white(),(-4.401,.48,z),(.058,.046,.048))
        line(black(),.007,(-4.372,.48,z),(-4.34,.48,-.36))
    finish('house/outlet')


def tableware():
    for beer in [True,False]:
        begin()
        m=mat("Bottle","622712" if beer else "311d16",0,.17)
        cap=trim() if beer else mat('Red crown','af1d19')
        tube(m,(0,0,0),(0,.184,0),.035,n=12)
        tube(m,(0,.184,0),(0,.224,0),.035,.016,12)
        tube(m,(0,.224,0),(0,.283,0),.016,.013,12)
        tube(cap,(0,.282,0),(0,.296,0),.016,n=12)
        tube(cap,(0,.067,0),(0,.144,0),.0357,n=12)
        print_at(4 if beer else 5,0,.107,.036,.063,.045)
        finish('props/beer' if beer else 'props/zero')
    begin()
    stem=mat("Leaf","4e8148")
    tube(white(),(0,0,0),(0,.129,0),.041,.053,12)
    tube(white(),(0,.129,0),(0,.18,0),.053,.026,12)
    line(stem,.004,(0,.158,0),(-.025,.294,-.006),(.016,.382,.018))
    for i in range(7):
        a=tau*i/7
        soft(white(),(.016+.026*cos(a),.38+.026*sin(a),.018),(.034,.034,.013),.79,n=6,rings=3)
    soft(trim(),(.016,.38,.032),(.032,.032,.02),1,n=7,rings=4)
    soft(stem,(-.053,.26,0),(.086,.016,.028),.69,n=7,rings=4)
    finish('props/daisy')

def split_pillows():
    # Keep the original linen and remove the two pillows from the bed's contact mesh.
    doc,data=f.read('furniture/bed')
    if len(doc['meshes'])==4:return
    assert doc['meshes'][2]['name']=='Ortho pillow'
    def extract(name,indices,frame):
        from copy import deepcopy
        f.doc=deepcopy(doc)
        f.doc.update(meshes=[deepcopy(doc['meshes'][i]) for i in indices],nodes=[frame],
                     scenes=[dict(nodes=[0])],scene=0,accessors=[],bufferViews=[])
        f.blob=bytearray()
        def copy_accessor(i):
            a=doc['accessors'][i]
            view=doc['bufferViews'][a['bufferView']]
            start=view.get('byteOffset',0)
            f.doc['accessors'].append(dict(a,bufferView=len(f.doc['bufferViews'])))
            f.doc['bufferViews'].append(dict(view,byteOffset=len(f.blob)))
            f.blob.extend(f.pad(data[start:start+view['byteLength']]))
            return len(f.doc['accessors'])-1
        for i,m in enumerate(f.doc['meshes']):
            f.doc['nodes'].append(dict(mesh=i,name=m['name']))
            for p in m['primitives']:
                p['indices']=copy_accessor(p['indices'])
                p['attributes']={k:copy_accessor(v) for k,v in p['attributes'].items()}
        frame['children']=list(range(1,1+len(indices)))
        f.save(name)
    extract('props/pillow-bed',[2],dict(translation=rot((3.080,-.538,-4.789),-.029),
                                      rotation=[0,-sin(.029/2),0,cos(.029/2)]))
    extract('furniture/bed',[0,1,4,5],dict(doc['nodes'][-1]))

if __name__ == "__main__":
    retrofit()
    labels()
    sofa()
    lantern()
    work()
    tableware()
    split_pillows()
    print(stats)
