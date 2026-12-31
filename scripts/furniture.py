"""Generate the chair and refit the exported studio GLBs. Run after export-world.mjs."""
from collections import defaultdict
from pathlib import Path
from math import cos, sin, sqrt, tau, pi
import json
import struct
import sys

ROOT = Path(__file__).resolve().parents[1] / "assets/world/furniture"


def read(name):
    data = (ROOT / (name + ".glb")).read_bytes()
    end = 20 + struct.unpack_from("<I", data, 12)[0]
    return json.loads(data[20:end]), bytearray(data[end+8:])


def pad(data, char=b"\0"):
    return data + char * (-len(data) % 4)


def accessor(rows, fmt, kind):
    index = len(doc['accessors'])
    offset = len(blob)
    blob.extend(pad(b"".join(struct.pack("<" + fmt, *v) for v in rows)))
    entry = dict(bufferView=len(doc["bufferViews"]), componentType=5125 if fmt=="I" else 5126,
                 count=len(rows), type=kind)
    if kind == "VEC3":
        entry.update(min=list(map(min, zip(*rows))), max=list(map(max, zip(*rows))))
    doc["accessors"].append(entry)
    doc["bufferViews"].append(dict(buffer=0, byteOffset=offset, byteLength=len(blob)-offset))
    return index


def flush_meshes():
    for (node, mat), (v, n, idx) in batches.items():
        # All fabric layers must share one origin for Bevy's distance fade.
        center = (0,.82,-.15) if node == "Upholstery" else None
        if center:
            v = [add(p,center,-1) for p in v]
        prim = dict(attributes=dict(POSITION=accessor(v,"fff","VEC3"), NORMAL=accessor(n,"fff","VEC3")),
                    indices=accessor(idx,"I","SCALAR"), material=mat)
        if (node,mat) in texcoords:
            prim["attributes"]["TEXCOORD_0"] = accessor(texcoords[node,mat],"ff","VEC2")
        label = f"{node} {mat}"
        doc["scenes"][0]["nodes"].append(len(doc["nodes"]))
        doc["nodes"].append(dict(name=label,mesh=len(doc["meshes"])))
        if center:
            doc["nodes"][-1]["translation"] = center
        doc["meshes"].append(dict(name=label,primitives=[prim]))
    batches.clear()
    texcoords.clear()


def save(name):
    flush_meshes()
    doc["buffers"] = [dict(byteLength=len(blob))]
    j = pad(json.dumps(doc,separators=(',',':')).encode(), b' ')
    data = struct.pack("<4sIII4s",b"glTF",2,28+len(j)+len(blob),len(j),b"JSON")
    (ROOT/(name+".glb")).write_bytes(data+j+struct.pack("<I4s",len(blob),b"BIN\0")+blob)


def material(name,rgb,metal=0,rough=.52):
    pbr = dict(baseColorFactor=[*rgb,1],metallicFactor=metal,roughnessFactor=rough)
    doc["materials"].append(dict(name=name,pbrMetallicRoughness=pbr,doubleSided=True))
    return len(doc['materials'])-1


batches = defaultdict(lambda: ([],[],[]))
texcoords = defaultdict(list)
node = "Swivel"
X,Y,Z = (1,0,0),(0,1,0),(0,0,1)


def add(a,b,t=1):
    return tuple(i+j*t for i,j in zip(a,b))


def cross(a,b):
    return tuple(a[i-2]*b[i-1]-a[i-1]*b[i-2] for i in range(3))


def unit(v):
    r = sqrt(sum(i*i for i in v))
    return tuple(i/r for i in v)


def grid(mat,w,h,sample,repeat=None):
    v,n,indices = batches[node,mat]
    for j in range(h+1):
        for i in range(w+1):
            p,normal = sample(i/w,j/h)
            a = len(v)
            v.append(p)
            n.append(normal)
            if repeat:
                texcoords[node,mat].append((i/w*repeat[0],j/h*repeat[1]))
            if i and j:
                indices.extend((k,) for k in (a-w-2,a-w-1,a,a-w-2,a,a-1))


def tube(mat,a,b,r,end=None,sides=12):
    delta = add(b,a,-1)
    axis = unit(delta)
    x = unit(cross(axis, X if abs(axis[0])<.9 else Z))
    y = cross(axis,x)
    def surface(u,t):
        d = add(tuple(cos(tau*u)*v for v in x),y,sin(tau*u))
        return add(add(a,delta,t),d,r+((end or r)-r)*t),d
    grid(mat,sides,1,surface)
    for t,sign in ((0,-1),(1,1)):
        center = a if t==0 else b
        grid(mat,sides,1,lambda u,k: (surface(sign*u,t)[0] if not k else center,
                                     tuple(sign*i for i in axis)))


def rail(mat,pts,r):
    for a,b in zip(pts,pts[1:]):
        tube(mat,a,b,r)


def cushion(mat,center,half,e=.38,tilt=0):
    def turn(x,y,z):
        return x, y*cos(tilt)-z*sin(tilt), y*sin(tilt)+z*cos(tilt)
    def sp(x,p):
        return (1 if x>=0 else -1)*abs(x)**p
    def vertex(u,v):
        lat = (v-.5)*pi
        a = (cos(tau*u)*cos(lat),sin(lat),sin(tau*u)*cos(lat))
        p = tuple(x+sp(t,e)*r for t,r,x in zip(a,half,center))
        n = unit(tuple(sp(t,2-e)/r for t,r in zip(a,half)))
        if tilt:
            p = add(center,turn(*(t-x for t,x in zip(p,center))))
            n = turn(*n)
        return p,n
    grid(mat,24,12,lambda u,v: vertex(1-u,v))


def fabric(width, height, point, normal, edge):
    global node
    node = "Upholstery"
    segments = 16
    def crossing(u, v):
        # Follow the straight segments between warp vertices. Sampling the
        # continuous lumbar curve here buries whole rows under the warp.
        i = min(int(v*segments),segments-1)
        a = point(u,i/segments)
        b = point(u,(i+1)/segments)
        p = add(a,add(b,a,-1),v*segments-i)
        return add(p,normal,.00065),normal

    # Thin ribbons follow the lumbar curve. The holes are open geometry.
    for i in range(width):
        grid(thread,1,segments,lambda u,v:(point((i+.12+.76*u)/width,v),normal))
    for j in range(height):
        grid(weft,12,1,lambda u,v:crossing(u,(j+.16+.68*v)/height))
    # One repeat of the filtered tile per warp/weft crossing. Keep the
    # curved silhouette, including the raised seat edges, at a distance.
    grid(cloth,12,20,lambda u,v:(point(u,v),normal),(width,height))
    node = "Swivel"
    for side in [0,1]:
        rail(rim,[point(side,k/20) for k in range(21)],edge)
        rail(rim,[point(k/12,side) for k in range(13)],edge)


def chair():
    global doc, blob, node, rim, thread, weft, cloth
    blob = bytearray()
    doc = dict(asset=dict(version="2.0"),scene=0,scenes=[dict(nodes=[])],
               materials=[],nodes=[],meshes=[],accessors=[],bufferViews=[])
    rim = material("Obsidian polymer",(.021,.024,.027),.05,.34)
    rubber = material("Rubber",(.008,.010,.012),0,.76)
    alloy = material("Satin aluminium",(.43,.48,.52),.80,.24)
    chrome = material("Piston",(.67,.69,.70),.9,.18)
    thread = material("Chair warp",(.038,.042,.044),0,.66)
    weft = material("Chair weft",(.118,.124,.130),0,.77)
    cloth = material("Chair weave",(.118,.124,.130),0,.74)
    node = "Caster base"
    for i in range(5):
        d = (sin(tau*i/5),0,cos(tau*i/5))
        side = cross(Y,d)
        a = add((0,.169,0),d,.032)
        b = add((0,.091,0),d,.323)
        tube(alloy,a,b,.032,.019)
        tube(alloy,add(a,Y,.018),add(b,Y,.014),.018,.015)
        p = add((0,.037,0),d,.323)
        tube(rim,p,b,.016)
        for k in [-1,1]:
            end = add(p,side,k*.032)
            tube(rubber,add(p,side,k*.006),end,.037,sides=20)
            tube(rim,end,add(end,side,k*.003),.028,sides=20)
            tube(alloy,end,add(end,side,k*.004),.010)
    for a,b,r,m in [(.102,.217,.049,alloy),(.19,.317,.033,rim),
                    (.278,.381,.021,chrome),(.319,.333,.028,alloy)]:
        tube(m,(0,a,0),(0,b,0),r,sides=24)
    node = "Swivel"
    cushion(rim,(0,.38,-.045),(.125,.042,.132))
    cushion(rubber,(0,.437,0),(.246,.031,.236))
    fabric(86,92,lambda u,v:((u-.5)*(.48-.05*(2*v-1)**6),
           .488+.013*(2*u-1)**2-.02*(2*v-1)**8,.229-.458*v),Y,.012)
    def back(u,t):
        x = (u-.5)*(.483-.088*t-.032*(2*t-1)**8)
        return x,.478+t*.621,-.218-.105*t+.066*sin(tau*t)+.052*(2*u-1)**2
    fabric(78,123,back,Z,.015)
    for sign in (-1,1):
        side = 0 if sign<0 else 1
        rail(alloy,[add(back(side,i/20),Z,-.019) for i in range(21)],.009)
        rail(alloy,[(sign*.07,.374,-.10),(sign*.116,.385,-.246),
                   (sign*.155,.53,-.235),add(back(side,.48),Z,-.017)],.017)
        rail(alloy,[(sign*.115,.407,0),(sign*.271,.429,-.061),(sign*.284,.582,-.046)],.017)
        tube(rim,(sign*.284,.49,-.053),(sign*.284,.687,-.03),.023)
        cushion(rim,(sign*.284,.691,.003),(.042,.022,.143))
        cushion(rubber,(sign*.284,.71,.003),(.041,.011,.141))
        for t in [.18,.47,.86]:
            pt=back(side,t)
            tube(chrome,pt,add(pt,X,.019*sign),.006)
    cushion(rim,(0,.676,-.229),(.194,.041,.018))
    tube(alloy,(0,1.065,-.336),(0,1.183,-.312),.019)
    tube(rim,(-.138,1.167,-.313),(.138,1.167,-.313),.021)
    fabric(56,24,lambda u,v:((u-.5)*(.31-.034*(2*v-1)**6),1.118+.137*v,
           -.286+.045*v+.021*(2*u-1)**2+.013*sin(pi*v)),Z,.012)
    tube(rim,(.05,.378,.02),(.222,.348,.09),.008)
    cushion(rim,(.235,.346,.096),(.03,.012,.02))
    save("office-chair")

def desk():
    global doc, blob, node
    doc,blob=read("desk")
    if any(n.get("name","").startswith("Level shoe") for n in doc['nodes']):
        return
    # Keep only the worktop, pad, monitor, stand and peripherals from the studio.
    for index,start,end in [(0,0,24),(4,0,24),(5,48,96),(6,96,520),(7,120,520)]:
        p = doc['meshes'][index]['primitives'][0]
        a = doc['accessors'][p["indices"]]
        offset = doc["bufferViews"][a["bufferView"]].get("byteOffset",0)+a.get("byteOffset",0)
        data = struct.unpack_from("<%dI"%a['count'],blob,offset)
        ids = [(i,) for i in data if start<=i<end]
        assert len(ids)%3==0
        p['indices']=accessor(ids,"I","SCALAR")
    paint=material("Powder coat",(.034,.039,.042),.58,.36)
    mid=material("Graphite steel",(.087,.096,.10),.69,.32)
    seal=material("Guide",(.009,.011,.014),.11,.57)
    node="Motor frame"
    cushion(paint,(0,.694,-.02),(1.05,.043,.048),.12)
    # Recess the collar through the walnut skirt into the underside of
    # the oak. The angled keypad meets it across the full width.
    node="Keypad mount"
    cushion(seal,(1.09,.732,.505),(.064,.022,.026),.12)
    node="Motor frame"
    # The moving readout and controls are drawn in lift/panel.rs.
    cushion(seal,(1.09,0.713,0.528),(0.065,0.015,0.029),.13,-0.5)
    for x in [-.99,.99]:
        node="Motor frame"
        cushion(paint,(x,.693,0),(.067,.041,.405),.17)
        cushion(paint,(x,.532,0),(.052,.16,.069),.15)
        node="Level sleeve"
        cushion(mid,(x,.414,0),(.057,.166,.074),.16)
        cushion(seal,(x,.568,0),(.059,.009,.076),.13)
        node="Level shoe"
        cushion(paint,(x,.248,0),(.062,.202,.081),.15)
        cushion(seal,(x,.446,0),(.064,.009,.084),.16)
        cushion(paint,(x,.048,0),(.063,.028,.446),.25)
        for z in [-.383,.383]:
            tube(seal,(x,0,z),(x,.028,z),.045)
            tube(mid,(x,.07,z),(x,.078,z),.011)
    save('desk')


if __name__ == "__main__":
    if len(sys.argv) > 2:
        raise SystemExit("usage: python furniture.py [world-directory]")
    if len(sys.argv) == 2:
        ROOT = Path(sys.argv[1]) / "furniture"
    desk()
    chair()
