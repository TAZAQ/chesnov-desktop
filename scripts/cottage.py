"""Rebuild the cottage additions after furniture.py. Python 3, numpy, Pillow.
Units are metres, Y up. Geometry is batched per finish and piece, not per screw.
"""
import json
import math
import random
from math import sin,cos,pi,tau,sqrt
import numpy as np
from PIL import Image,ImageDraw,ImageFont
import furniture as f

root=f.ROOT.parent
f.ROOT=root
X,Y,Z=f.X,f.Y,f.Z
rng=random.Random(709)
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
def oak():return mat("Oiled elm","ddb389",0,.45,"oak_veneer_01_diff_1k.jpg")
def wood():return mat("Walnut","966446",0,.52,"oak_veneer_01_diff_1k.jpg")
def white():return mat("Ivory ceramic","faf9f2",0,.25)
def black():return mat("Powder graphite","23282d",.35,.32)
def trim():return mat("Champagne brass","d6a467",.73,.3)
def steel():return mat("Brushed steel","c0c6c7",.72,.26)
def glass():return mat("Glass panes","d5e8ed",0,.1,alpha=.09)
def finish(name):
    stats[name]=sum(len(g[2])//3 for g in f.batches.values())
    f.save(name)
def xyz(p):return tuple(float(v) for v in p)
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
def remove(i,mask):
    p=prim(i)
    a=f.doc['accessors'][p['indices']]
    idx=data(p['indices']).reshape(-1,3)
    keep=idx[~mask[idx].any(1)]
    idx[:len(keep)]=keep
    if keep.size:a.update(count=int(keep.size),min=[int(keep.min())],max=[int(keep.max())])
    else:
        for node in f.doc['nodes']:
            if node.get('mesh')==i:node.pop('mesh')

def retrofit():
    d=raw("furniture/desk")
    d['nodes'][9]['children']=[0,4]
    f.save("furniture/desk")
    # Individual lanterns and pull handles will now move with their owners.
    d=raw("house/deck")
    d['scenes'][0]['nodes']=[0,3,4]
    f.save("house/deck")
    d=raw("house/windows")
    if 'extended' not in d['asset'].get('extras',{}):
        d['asset']['extras']={'extended':True}
        remove(0,np.arange(len(vertices(0)))>=5*24)
        f.save("house/windows")
    d=raw("house/shell")
    if 'extended' not in d['asset'].get('extras',{}):
        d['asset']['extras']={'extended':True}
        for i,groups in [(4,[2,3]),(5,[*range(34,54),55]),(6,range(14,22)),(7,[*range(12),16,17,18]),(8,[1]),(10,[0])]:
            remove(i,np.isin(np.arange(len(vertices(i)))//24,list(groups)))
        # Cut both side walls at the window bays. The new layered walls fill these runs.
        for i,k,z in [(1,1,3.55),(2,1,5.08)]:
            v=vertices(i)[k*24:k*24+24]
            v[v[:,2]>5,2]=z
        for i in (0,1,2,3,4,5,7,8,11,12):
            v=vertices(i)
            if i==2:v=v[:24]
            v[v[:,2]>5.11,2]+=3.2
            bounds(i)
        side=vertices(11)
        side[(side[:,0]<-4.49)&(side[:,2]>5.11),2]=5.08
        f.save("house/shell")
    d=raw("house/roof")
    if 'extended' not in d['asset'].get('extras',{}):
        d['asset']['extras']={'extended':True}
        for i in [0,1]:
            v=vertices(i)
            if i==0:
                x,y,z=v.reshape(-1,24,3).mean(1).T
                strip=(abs(x)>4.69)&(abs(x)<4.83)&(y<3.51)&(z<5.64)&(((x>0)&(z>3.49))|((x<0)&(z>5.04)))
                remove(i,np.repeat(strip,24))
            v[v[:,2]>5.1,2]+=3.2
            bounds(i)
        f.save("house/roof")

def expand_garden():
    # Keep the original collision samples in garden.bin. garden::cell inverts
    # this map, so both sides of the house still meet the patio steps.
    for stem in ('trees','rocks','understory','paths','windthrow','ground','flowers'):
        name='nature/'+stem
        d=raw(name)
        if 'extended' in d['asset'].get('extras',{}):continue
        d['asset']['extras']={'extended':True}
        def stretch(z):return z+3.2*np.clip((z-.6)/4.9,0,1)
        def court(x,z):
            u,v=x-6.7,z+13.42
            return np.maximum(np.abs(.847255*u+.531186*v-3.13)-2.15,np.abs(-.531186*u+.847255*v-.65)-2.24)
        for node in d['nodes']:
            if 'mesh' not in node: continue
            x,y,z=node.get('translation',[0,0,0])
            if x or y or z:
                if court(x,z)<(.48 if stem in ['trees','rocks'] else .1):
                    node.pop('mesh')
                elif z>.6: node['translation'][2]=float(stretch(z))
                continue
            i=node['mesh']
            p=vertices(i)
            dist=court(p[:,0],p[:,2])
            if stem=='ground':
                h=np.clip((.7-dist)/.95,0,1)
                p[:,1]=p[:,1]*(1-h)+np.minimum(-.535,p[:,1])*h
            elif stem!='paths' and (dist<.1).any():
                remove(i,dist<.1)
            p[:,2]=stretch(p[:,2])
            bounds(i)
        f.save(name)

def interior():
    # Reuse the studio's licensed landscape, including its original bytes.
    d=raw("house/shell")
    photo=next(i for i in d["images"] if i.get("name")=="qwantani_sunset_1k.png")
    view=d['bufferViews'][photo['bufferView']]
    start=view['byteOffset']
    picture=f.blob[start:start+view['byteLength']]
    if not d['asset']['extras'].get("kitchen"):
        d['asset']['extras']['kitchen']=True
        remove(3,np.arange(len(vertices(3)))//24==3)
        # Refilter only the remaining indices, preserving the earlier cuts.
        remove(5,np.isin(np.arange(len(vertices(5)))//24,[2,3]))
        f.save("house/shell")
    begin()
    f.doc['images']=[dict(mimeType="image/png",bufferView=0)]
    f.doc['textures']=[dict(source=0)]
    f.doc['bufferViews'].append(dict(buffer=0,byteOffset=0,byteLength=len(picture)))
    f.blob.extend(picture)
    f.blob.extend(bytes(-len(f.blob)%4))
    paper=mat("Bedroom art","ffffff")
    f.doc['materials'][paper]["pbrMetallicRoughness"]["baseColorTexture"]=dict(index=0)
    plaster=mat("Lime plaster","f5ede1",0,.92,"white_plaster_02_diff_1k.jpg")
    ash=mat("Cabin cedar","996e50",0,.72,'oak_veneer_01_diff_1k.jpg')
    cloth=mat("Cotton","ebdfcc",0,.93)
    green=mat("Evergreen","364d46")
    # New ceiling bay, reveals and insulated exterior walls.
    box(wood(),(0,3.29,6.17),(9,.34,.23))
    for sign,start,win,width,base,high in [(-1,5.08,6.71,1.35,1.09,2.38),(1,3.55,4.78,.85,1.78,2.51)]:
        def wall(a,b,lo,hi):
            box(plaster,(sign*4.6,(lo+hi)/2,(a+b)/2),(.2,hi-lo,b-a))
            box(ash,(sign*4.739,(lo+hi)/2,(a+b)/2),(.082,hi-lo,b-a))
            for z in np.arange(start,8.85,.238):
                if a<z<b: box(ash,(sign*4.8,(lo+hi)/2,z),(.045,hi-lo,.035))
        a,b=win-width/2,win+width/2
        wall(start,a,0,3.63)
        wall(b,8.88,0,3.63)
        wall(a,b,0,base)
        wall(a,b,high,3.63)
        for z in (a,b):box(wood(),(sign*4.596,(base+high)/2,z),(.39,high-base+.14,.077))
        for y in (base,high):box(wood(),(sign*4.591,y,win),(.41,.084,width+.14))
        box(oak(),(sign*4.46,base+.02,win),(.23,.05,width+.22))
        angle=-.23 if sign==1 else 0
        # The transom tilts into the room about its lower hinge.
        def sash(m,y,z,s):
            box(m,f.add((sign*4.575,base,win),rot((0,y,z),roll=-angle)),s,roll=-angle)
        for y in [.066,high-base-.065]:sash(black(),y,0,(.046,.048,width-.06))
        for z in (-width/2+.065,width/2-.065):sash(black(),(high-base)*.5,z,(.052,high-base-.09,.05))
        sash(glass(),(high-base)*.5,0,(.005,high-base-.152,width-.15))
        if sign==-1:
            line(trim(),.015,(-4.135,2.535,5.81),(-4.135,2.535,7.61))
            for side in (-1,1):
                for i in range(24):
                    def drape(t,h):
                        return -4.137+.048*cos(t*pi*.6)-.065*h*h,2.53-h*(1.63+.013*cos(t)),win+side*(.045+t*.034)
                    quad(cloth,drape(i,0),drape(i+1,0),drape(i+1,1),drape(i,1))
        else:
            sash(steel(),.535,0,(.095,.023,.128))
    def partition(x,z,w,d):
        box(plaster,(x,1.73,z),(w,3.46,d))
        for y,h in ((.066,.132),(3.34,.235)):
            box(wood(),(x,y,z),(w+.02,h,d+.02))
    partition(-3.55,5.135,1.9,.12)
    partition(-1.342,6.917,.115,3.565)
    partition(3.55,3.57,1.90,.12)
    partition(3.55,5.984,1.90,.12)
    for z,w in ((4.02,.91),(5.76,.46)):partition(2.6,z,.11,w)
    # Passages with wood reveals, open pocket doors.
    for x,z,w,ang in [(-1.978,5.135,1.236,0),(2.6,5.00,1.06,pi/2)]:
        def part(m,u,y,b,h,d=.16,t=0):
            box(m,f.add((x,y,z),rot((u,0,t),ang)),(b,h,d),ang)
        part(plaster,0,2.942,w,1.035,.119)
        part(wood(),0,2.415,w+.09,.102)
        for sign in (-1,1):part(wood(),sign*w/2,1.19,.079,2.38)
    # Soft vertical strips behind the television and a long walnut ledge.
    for i in range(4):box(wood(),(1.37+i*.054,1.73,8.589),(.03,3.45,.112))
    box(wood(),(0,.509,8.43),(2.48,.082,.39))
    box(black(),(0,.595,8.41),(1.1,.09,.12))
    box(steel(),(0,.58,8.346),(1.04,.015,.006))
    box(black(),(0,1.621,8.578),(2.46,1.402,.096))
    # Dark reflective 110 inch panel with a slim brushed bezel.
    screen=mat('OLED','19222a',.51,.115)
    box(screen,(0,1.623,8.524),(2.436,1.37,.009))
    box(trim(),(0,.93,8.524),(.07,.01,.009))
    box(mat("Standby","c43120",emit=[.6,.01,.003]),(.067,.93,8.522),(.006,.006,.003))
    box(wood(),(-1.426,1.83,6.57),(.09,1.205,1.12))
    box(white(),(-1.478,1.83,6.57),(.015,1.12,1.04))
    label(paper,-1.487,1.83,6.57,.899,.974,(.285,0,.715,1),yaw=-pi/2)
    for x in (-4.105,-2.055):
        for dx in [-.159,.159]:
            for dz in [-.155,.155]:
                tube(black(),(x+dx,.005,8.12+dz),(x+dx,.246,8.12+dz),.017)
        box(wood(),(x,.361,8.12),(.45,.295,.418))
        for y in [.299,.435]:
            box(oak(),(x,y,7.908),(.427,.124,.026))
            box(trim(),(x,y,7.88),(.104,.011,.035))
        box(wood(),(x,.528,8.12),(.477,.042,.442))
    tube(black(),(-3.988,.006,5.66),(-3.988,.052,5.66),.187,n=18)
    tube(trim(),(-3.988,.042,5.66),(-3.988,1.685,5.66),.017,n=10)
    tube(mat('Lantern diffuser','fff2d6',emit=[1,.57,.23]),(-3.988,1.328,5.66),(-3.988,1.71,5.66),.252,.18,20)
    for y,r in [(1.327,.254),(1.71,.182)]:
        tube(trim(),(-3.988,y,5.66),(-3.988,y+.012,5.66),r,n=20)
    finish('house/rooms')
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
    begin()
    for x in (-.747,.747):box(black(),(x,1.27,0),(.044,2.54,.048))
    for y in (.043,2.495):box(black(),(0,y,0),(1.495,.069,.055))
    box(glass(),(0,1.263,0),(1.46,2.389,.006))
    for s in (-1,1):
        for y in (.94,1.374):tube(trim(),(.736,y,0),(.736,y,.089*s),.012)
        tube(trim(),(.736,.927,.089*s),(.736,1.39,.089*s),.016)
    finish('house/slider')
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

def bath():
    begin()
    tile=mat("Pearl porcelain","e5edea",0,.43)
    joint=mat("Grout","9faca9")
    box(joint,(3.56,.006,4.78),(1.83,.012,2.284))
    for i in range(4):
        for j in range(5):box(tile,(2.885+.459*i,.014,3.862+.458*j),(.456,.01,.455))
    for z in [3.65,5.905]:
        box(joint,(3.575,1.305,z),(1.82,2.61,.011))
        for i in range(3):
            for j in range(7):
                box(tile,(2.97+.601*i,.193+j*.37,z+(.012 if z<4 else -.012)),(.598,.367,.016))
    box(tile,(4.475,.883,4.788),(.045,1.727,2.258))
    # A level floor runs straight into the shower.
    box(steel(),(3.64,.022,3.81),(.62,.006,.062))
    for i in range(8):box(black(),(3.38+i*.074,.026,3.81),(.056,.004,.014))
    box(mat("Shower panel","9cc6c6",0,.14,alpha=.16),(4.007,1.02,4.477),(.886,2.,.012))
    for x in [3.56,4.44]:box(trim(),(x,1.023,4.477),(.017,2.,.024))
    line(steel(),.016,(3.83,.987,3.734),(3.83,2.157,3.734),(3.83,2.157,4.024))
    tube(steel(),(3.83,2.125,4.024),(3.83,2.16,4.024),.137,n=16)
    tube(black(),(3.83,2.12,4.024),(3.83,2.127,4.024),.122,n=16)
    tube(steel(),(3.666,1.04,3.74),(3.995,1.04,3.74),.033)
    line(steel(),.009,(3.78,1.017,3.74),(3.727,.695,3.854),(3.565,.591,3.802),(3.451,.705,3.74),(3.49,1.43,3.753))
    tube(steel(),(3.49,1.428,3.742),(3.5,1.577,3.776),.024,.047)
    # Concealed cistern, oval seat, small basin and lit mirror.
    box(tile,(3.126,.583,5.8),(.866,1.13,.185))
    box(steel(),(3.125,.938,5.70),(.199,.128,.018))
    box(white(),(3.125,.944,5.685),(.13,.066,.013))
    soft(white(),(3.126,.275,5.484),(.389,.335,.586),.61)
    soft(white(),(3.126,.453,5.469),(.393,.055,.568),.5)
    box(wood(),(4.21,.489,5.316),(.439,.512,.765))
    for y in [.365,.611]:
        box(oak(),(3.984,y,5.316),(.032,.221,.76))
        box(trim(),(3.96,y+.074,5.316),(.042,.013,.124))
    soft(white(),(4.196,.803,5.316),(.511,.137,.794),.21)
    soft(tile,(4.165,.87,5.31),(.313,.011,.559),.52)
    line(steel(),.018,(4.357,.851,5.31),(4.357,1.064,5.31),(4.19,1.064,5.31),(4.19,1.029,5.31))
    box(trim(),(4.417,1.575,5.56),(.048,.89,.592))
    box(mat("Silver mirror","d4e5e8",.86,.098),(4.388,1.576,5.56),(.012,.868,.569))
    box(mat("Frosted mirror","fff9ea",emit=[2.,1.8,1.39]),(4.373,1.975,5.56),(.018,.021,.496))
    finish("house/bath")

def kitchen():
    begin()
    sage=mat("Sage fronts","779389",0,.55)
    quartz=mat("Honed limestone","e9e5d8",0,.36)
    dark=mat("Induction","11161d",.37,.19)
    def front(x,y,w,h,z):
        box(sage,(x,y,z),(w,h,.036))
        box(trim(),(x,y+.5*h-.06,z+.034),(min(w*.39,.27),.016,.031))
    # Fridge, oven, drawers and open work surface.
    box(black(),(-1.715,1.066,-.037),(.694,2.088,.596))
    for y,h in [(.352,.62),(1.42,1.471)]:
        soft(steel(),(-1.715,y,.288),(.678,h,.113),.11)
        box(black(),(-1.456,y,.363),(.027,h*.61,.043))
    box(wood(),(.354,.477,-.048),(3.377,.802,.592))
    box(black(),(.354,.057,-.08),(3.33,.107,.52))
    box(quartz,(.354,.89,-.023),(3.412,.06,.697))
    box(quartz,(.354,1.326,-.353),(3.456,.818,.039))
    for i in range(5):
        x=-1.011+.68*i
        if not i:
            box(dark,(x,.503,.261),(.652,.655,.082))
            box(steel(),(x,.759,.307),(.651,.137,.013))
            print_at(6,x,.756,.316,.242,.077)
            for s in [-1,1]:tube(black(),(x+s*.231,.76,.313),(x+s*.231,.76,.342),.036)
            box(steel(),(x,.637,.334),(.55,.029,.052))
            box(mat("Oven door","30343b",.48,.117),(x,.407,.308),(.517,.318,.017))
            for y in (.32,.358):box(black(),(x,y,.318),(.492,.01,.007))
        else:
            for j in range(3):front(x,.224+j*.256,.672,.251,.274)
        if i in (0,1,4):
            a=-1.071+.547*i if i<2 else x
            w=.545 if i<2 else .674
            box(wood(),(a,1.983,-.187),(w,.63,.325))
            front(a,1.983,w-.009,.619,-.011)
    # Slim grout lines are material-batched. The shelf crosses the gap
    # between cupboards and remains accessible above the plate rack.
    for j in range(5):box(steel(),(.354,.997+j*.145,-.332),(3.451,.002,.003))
    for j in range(4):
        for i in range(11):
            box(steel(),(-1.238+i*.303+(j%2)*.151,1.07+j*.145,-.332),(.002,.144,.003))
    # 70 cm clear worktop between sink and hob.
    box(dark,(-.577,.93,.002),(.633,.019,.479))
    for x,r in [(-.73,.131),(-.415,.112)]:
        for i in range(22):
            p=lambda k:(x+r*cos(k*tau/22),.941,-.012+r*sin(k*tau/22))
            quad(steel(),p(i),p(i+1),(x+(r-.003)*cos((i+1)*tau/22),.941,-.012+(r-.003)*sin((i+1)*tau/22)),(x+(r-.003)*cos(i*tau/22),.941,-.012+(r-.003)*sin(i*tau/22)))
    for i in range(6):box(steel(),(-.67+i*.035,.941,.194),(.012,.002,.008))
    box(steel(),(.79,.924,.014),(.665,.018,.491))
    soft(mat("Basin","515d62",.39,.38),(.79,.934,.014),(.578,.012,.418),.28)
    tube(steel(),(.787,.939,-.041),(.787,.944,-.041),.045)
    line(steel(),.018,(.77,.919,-.284),(.77,1.224,-.284),(.77,1.277,-.213),(.77,1.277,-.038),(.77,1.208,-.038))
    box(wood(),(.669,1.541,-.217),(.935,.043,.284))
    for i in range(7):
        x=.273+i*.049
        line(steel(),.004,(x,1.558,-.26),(x,1.643,-.269),(x,1.643,-.102),(x,1.559,-.101),n=5)
        if i in (1,3,5):tube(white(),(x+.016,1.679,-.18),(x+.032,1.679,-.18),.118,n=16)
    for x in (.788,.989):
        tube(white(),(x,1.563,-.17),(x,1.687,-.17),.041,.051,12)
        tube(dark,(x,1.687,-.17),(x,1.69,-.17),.045)
        line(white(),.01,(x+.035,1.581,-.17),(x+.085,1.598,-.17),(x+.082,1.654,-.17),(x+.036,1.661,-.17))
    # Air fryer, kettle and supplies.
    soft(black(),(-1.132,1.103,.008),(.322,.366,.334),.31)
    box(steel(),(-1.132,1.127,.18),(.277,.016,.026))
    box(black(),(-1.132,1.047,.212),(.041,.135,.063))
    print_at(6,-1.132,1.2,.18,.124,.043)
    tube(black(),(1.38,.919,.048),(1.38,.949,.048),.111,n=16)
    tube(white(),(1.38,.947,.048),(1.38,1.154,.048),.105,.075,16)
    tube(black(),(1.38,1.152,.048),(1.38,1.165,.048),.078,n=16)
    tube(steel(),(1.311,1.065,.048),(1.238,1.156,.048),.046,.029)
    line(black(),.016,(1.449,1.135,.048),(1.523,1.117,.048),(1.522,.984,.048),(1.456,.973,.048))
    for i in range(3):
        x=1.332+i*.178
        box([sage,oak(),white()][i],(x,1.013,-.225),(.159,.185,.111))
        print_at(i+1,x,1.025,-.168,.155,.066)
    red=mat("Red tin","bc2022")
    tube(red,(1.882,.92,-.19),(1.882,1.099,-.19),.073,n=18)
    tube(trim(),(1.882,1.099,-.19),(1.882,1.115,-.19),.075,n=18)
    print_at(0,1.882,1.022,-.115,.126,.05)
    tube(sage,(1.824,.92,.097),(1.824,1.067,.097),.064,.074,14)
    for i in range(5):
        x=1.824+(i-2)*.036
        h=1.155+[.065,.023,.095,.064,.0][i]
        tube(steel() if i not in (2,3) else wood(),(1.824,1.011,.092),(x,h,.1),.008)
        if i in [2,3]:box(steel(),(x,h+.044,.1),(.027,.121 if i==2 else .09,.005),roll=-.089)
        elif i==1:
            for k in [-1,0,1]:box(steel(),(x+k*.008,h+.026,.1),(.004,.058,.005))
        else:soft(steel(),(x,h+.015,.097),(.032,.049,.015),1,n=7,rings=4)
    finish("house/kitchen")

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
    box(white(),(x-.101,.49,0),(.013,.429,.452))
    box(black(),(x-.002,.49,-.231),(.206,.429,.012))
    box(white(),(x,.49,.228),(.215,.429,.016))
    box(mat("Panel","7fa7ab",0,.1,alpha=.19),(x+.104,.49,-.006),(.005,.416,.445))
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
    box(white(),(-.855,.683,-.356),(.65,.054,.062))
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

def wardrobe():
    begin()
    denim=mat("Navy twill","364655",0,.89)
    cuff=mat("Cuff","1e2936")
    canvas=mat("Ochre ripstop","b06832",0,.9)
    # Hook on the slatted panel. Sleeves droop to each side of the zipper.
    z=8.258
    soft(denim,(1.559,1.127,z),(.202,.755,.437),.54)
    soft(cuff,(1.56,1.486,z),(.21,.105,.214),.63)
    for s in [-1,1]:
        tube(denim,(1.581,1.39,z+s*.147),(1.639,.872,z+s*.308),.101,.062)
        tube(cuff,(1.639,.872,z+s*.308),(1.643,.819,z+s*.32),.065,.053)
        line(cuff,.007,(1.657,.93,z+.055*s),(1.636,1.065,z+.155*s))
    box(trim(),(1.662,1.105,z),(.007,.639,.008))
    box(trim(),(1.671,1.401,z),(.009,.042,.016))
    line(denim,.012,(1.517,1.48,z),(1.53,1.566,z),(1.565,1.566,z))
    soft(canvas,(1.553,.684,7.408),(.239,.429,.354),.49)
    soft(wood(),(1.687,.608,7.411),(.116,.213,.314),.44)
    for s in (-1,1):
        box(cuff,(1.748,.631,7.411+s*.081),(.016,.109,.032))
        box(trim(),(1.762,.63,7.411+s*.081),(.021,.025,.042))
    line(cuff,.019,(1.56,.879,7.351),(1.56,.948,7.39),(1.56,.948,7.47),(1.56,.879,7.483))
    for z in [7.596,7.744]:
        soft(white(),(1.598,.028,z),(.292,.051,.121),.51)
        soft(denim,(1.598,.073,z),(.282,.085,.123),.59)
        soft(denim,(1.541,.112,z),(.167,.081,.12),.51)
        for i in range(4):box(white(),(1.618+i*.015,.133-i*.006,z),(.006,.009,.067))
    finish("house/wardrobe")

def hearth():
    begin()
    coal=mat("Charcoal","332927")
    glow=mat("Embers","ad3813",emit=[.68,.083,.012])
    chamotte=mat("Fire brick","f0b879",0,.88)
    mortar=mat("Joint","82705c",0,.93)
    granite=mat("Cut stone","afa594",0,.82)
    wall=mat("Reclaimed brick","f5c2a8",0,.83,"red_brick_03_diff_1k.jpg")
    box(mortar,(3.13,-.525,.65),(4.33,.217,4.52))
    stone=[mat("Paving "+str(i),c,0,.81,"grey_plaster_02_diff_1k.jpg") for i,c in enumerate(["dfcdb9","d5c7b3","bfbbb4","cfc5b8"])]
    for j in range(10):
        for i in range(8):
            box(rng.choice(stone),(1.24+.54*i,-.435,.45*j-1.375),(.533,.078,.442))
    # Pan on the left hob. Under-counter niches for wood.
    x=3.17
    for u in [-1.479,-.67,.67,1.479]:
        box(wall,(x+u,.006,-.702),(.176,.803,.823))
    box(wall,(x,.068,-1.082),(3.1,.934,.119))
    box(granite,(x,.481,-.709),(3.191,.12,.934))
    for i in range(3):
        for j in range(5-i):
            a=x-.49+.119*i+j*.237
            tube(wood(),(a,-.275+i*.174,-1.),(a,-.275+i*.174,-.37+rng.uniform(-.031,.03)),.106,n=8)
    box(wall,(x,1.043,-1.051),(1.51,1.046,.151))
    for s in [-1,1]:
        box(wall,(x+s*.655,1.01,-.666),(.224,.953,.801))
        for i in range(6):box(chamotte,(x+s*.629,.604+i*.115,-.226),(.18,.108,.096))
    # Voussoirs follow a shallow arch.
    for i in range(13):
        a=(i-6)*.116
        box(chamotte,(x+.925*sin(a),.525+.925*cos(a),-.225),(.105,.157,.111),roll=-a)
    for s in [-1,1]:
        box(wall,(x+s*.463,1.395,-.659),(.448,.326,.77))
    box(wall,(x,1.537,-.669),(1.541,.254,.819))
    for i in range(4):
        box(wall,(x,1.72+i*.126,-.671),(1.415-i*.245,.13,.766-i*.063))
    box(wall,(x,2.391,-.676),(.566,.542,.522))
    box(granite,(x,2.686,-.676),(.686,.076,.621))
    box(coal,(x,.575,-.628),(1.12,.071,.644))
    for j in range(4):
        for i in range(8):
            soft(glow if rng.random()<.54 else coal,(x-.468+i*.133,rng.uniform(.603,.647),-.382-j*.142),(.135,.084,.11),.64,rng.random()*.42,n=6,rings=3,yaw=rng.random())
    for i in range(10):tube(black(),(x-.508+i*.112,.727,-.924),(x-.508+i*.112,.727,-.276),.012,n=6)
    tube(steel(),(x-.566,1.275,-.533),(x+.566,1.275,-.533),.016)
    roast=mat("Smoked brisket","a44b2a",0,.32)
    for i in range(3):
        a=x-.312+i*.31
        line(steel(),.008,(a,1.091,-.55),(a,1.288,-.568),(a,1.306,-.534),(a,1.243,-.502))
        soft(roast,(a,1.01-.054*(i%2),-.549),(.237,.319,.164),.66,.08,n=10,rings=5,yaw=.24*i)
        for k in range(3):box(coal,(a,1.059-.054*(i%2)-.048*k,-.469),(.161,.008,.006),roll=-.156)
    tube(black(),(2.086,.544,-.653),(2.086,.702,-.653),.203,.251,14)
    tube(steel(),(2.086,.702,-.653),(2.086,.72,-.653),.256,n=14)
    tube(black(),(2.086,.721,-.653),(2.086,.781,-.653),.042)
    for i in [-1,1]:box(black(),(2.086+i*.257,.662,-.653),(.099,.024,.094))
    box(oak(),(4.294,.554,-.631),(.528,.029,.394))
    for i in range(2):
        a=4.171+.127*i
        tube(black(),(a,.586,-.504),(a,.586,-.312),.019)
        tube(steel(),(a,.586,-.735),(a,.586,-.504),.007)
        soft(steel(),(a,.59,-.76),(.095,.021,.131),.75,n=8,rings=4)
    finish("house/cook")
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

def layout():
    sheet=root/'layout.json'
    parts={p['id']:p for p in json.loads(sheet.read_text(encoding="utf-8-sig"))}
    def add(id,model,at=(0,0,0),yaw=0,size=None,kg=0,parent=None,flat=False,round=False,scale=1):
        p=dict(id=id,model=model,at=at,yaw=yaw)
        if parent:p['parent']=parent
        if size:
            p['body']=dict(mode='carry' if kg else 'fixed',size=size,kg=kg,surface=flat,round=round)
        if scale!=1:p['scale']=scale
        parts[id]=p
    for i in [0,1,2]:parts.pop("sconce-"+str(i),None)
    for name,z in [('entrance',3.2),('door',7.99),('hall',7.851),('sandals',7.728),('cabinet',4.17)]:
        parts[name]['at'][2]=z
    parts['cabinet']['body']['kg']=132
    parts['workbench']['body']['kg']=58
    parts['lamp']['body'].update(mode="carry",kg=1.81)
    parts['bed']['at']=[-3.18,0,7.28]
    parts['plant-1']['at']=[-3.029,0,4.465]
    parts['plant-6']['at']=[3.91,0,7.85]
    for i in range(7):
        parts['plant-'+str(i)]['body'].update(mode="carry",kg=15+i*.45)
    for name in ['books','phone','laptop','notebook','notebook-closed','vase-a','vase-b','vase-c']:
        parts[name]['body']['surface']=True
    add('wing','house/rooms')
    add('bath','house/bath')
    add('kitchen','house/kitchen',[-4.105,0,2.96],90)
    add('clothes','house/wardrobe')
    add('sofa','furniture/sofa',[0,0,5.18],0,[2.3,.463,.962],flat=True)
    parts['sofa']['body'].update(mode='slide',kg=83)
    for s,name in [(-1,'rust'),(1,'ivory')]:
        add('pillow-'+name,'props/pillow-'+name,[s*.775,.463,.069],
            math.degrees(-.46*s),[.36,.42,.205],.54,'sofa')
    parts['bed']['body']['surface']=True
    for side,x,z,angle in [('right',-.345,.739,.029),('left',.345,.643,-.264)]:
        add('bed-pillow-'+side,'props/pillow-bed',[x,.538,z],math.degrees(angle),
            [.638,.113,.412],.9,'bed',flat=True)
    for s in [-1,1]:
        add('slider-left' if s<0 else 'slider-right','house/slider',[s*2.315,0,-1.876],0 if s<0 else 180,[1.539,2.54,.06])
    add('outlets','house/outlet')
    add('computer','house/rig',parent='workbench')
    for id,pos,size,kg,flat in [
        ('monitor',[.005,.806,-.210],[.812,.578,.223],6.3,False),
        ('mat',[.093,.806,.21],[.837,.004,.357],.34,True),
        ('keyboard',[.014,.810,.218],[.446,.0325,.143],.856,True),
        ('mouse',[.372,.810,.22],[.069,.045,.127],.1,False),
        ('headset',[.701,.806,.173],[.205,.064,.209],.165,False)]:
        if id in ('keyboard','mouse'):
            pos=[round(a-b,5) for a,b in zip(pos,parts['mat']['at'])]
            add(id,'props/'+id,pos,0,size,kg,'mat',flat)
        else:
            add(id,'props/'+id,pos,0,size,kg,"workbench",flat)
    for i,(x,y,z,s) in enumerate([(-2.66,0,-5.64,1),(2.66,0,-5.64,1),(-3.015,0,-5.5,.64),(3.015,0,-5.5,.64),(-.555,-.523,-11.05,1),(6.7,1.62,-13.42,1)]):
        add('lantern-'+str(i),'props/hurricane',[x,y,z],0,[.244*s,.52*s,.244*s],1.45*s if i!=5 else 0,scale=s)
    angle=-.56
    add('barbecue','house/cook',[6.7,0,-13.42],math.degrees(angle))
    for i,(name,x,z) in enumerate([('daisy',.025,-.143),('beer',-.261,.135),('beer',-.389,.049),('zero',.333,-.12),('zero',.243,.135)]):
        at=f.add((6.7,.587,-13.42),rot((x,0,z),angle))
        add('table-'+str(i),'props/'+name,at,math.degrees(angle)+i*4,[.104,.404,.104] if not i else [.07,.296,.07],.57,flat=bool(i),round=True)
    sheet.write_text('[\n  '+',\n  '.join(json.dumps(p,separators=(',',':')) for p in parts.values())+'\n]\n',encoding='utf-8',newline='\n')


if __name__ == "__main__":
    retrofit()
    expand_garden()
    labels()
    interior()
    wardrobe()
    work()
    bath()
    kitchen()
    hearth()
    split_pillows()
    layout()
    print(stats)
