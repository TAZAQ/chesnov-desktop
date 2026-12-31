"""Run after exterior_detail.py to open the deck and furnish the two vacated rooms."""
from math import pi, tau
import numpy as np
import cottage as c
from cottage import f, box, tube, wood, oak, trim, black, mat
import interior_detail as d


def deck():
    doc = c.raw('house/deck')
    extras = doc['asset']['extras']
    if not extras.get('east_exit'):
        # The railing export stores 48 vertices per timber. Retain the end
        # bays, respacing the slats while preserving their cross sections.
        pieces = c.vertices(3).reshape(-1, 48, 3)
        assert len(pieces) == 175 and np.isclose(pieces[135,:,2].mean(), -3.385)
        omit = np.zeros(len(pieces), dtype=bool)
        omit[152:165] = True
        omit[174] = True
        c.remove(3, omit.repeat(48))
        for start, old, new, n in [(135,-3.385,-2.872,4), (140,-4.685,-4.828,6)]:
            pieces[start:start+5,:,2] += new - old
            for i in (8,10):
                x,y,z = c.vertices(i).T
                z[(x>4.35) & (y>.05) & (abs(z-old)<.08)] += new - old
            first = 145 if start == 135 else 165
            beam = pieces[first:first+3,:,2]
            beam[abs(beam-old)<.1] += new - old
            end = -2.085 if start == 135 else -5.985
            for slat, z in zip(pieces[first+3:], np.linspace(end,new,n+2)[1:-1] if start == 135
                               else np.linspace(new,end,n+2)[1:-1]):
                slat[:,2] += z - slat[:,2].mean()
    for node in doc['scenes'][0]['nodes']:
        i = doc['nodes'][node]['mesh']
        tri = c.vertices(i)[c.data(c.prim(i)['indices']).reshape(-1,3)]
        assert not ((tri[:,:,0].max(1)>4.34) & (tri[:,:,1].max(1)>.01)
                    & (tri[:,:,2].max(1)>-4.74999) & (tri[:,:,2].min(1)<-2.95001)).any(), i
    if not extras.get('east_exit'):
        extras['east_exit'] = True
        f.save('house/deck')


def place(name, pos, yaw, scale):
    # Reuse the studio's textured chair and plant, batching each finish once.
    dest, blob = f.doc, f.blob
    src = c.raw(name)
    rotation = c.rotation(yaw)
    for m in src['materials']:
        pbr = m['pbrMetallicRoughness']
        for info in (m.get('normalTexture'), m.get('occlusionTexture'),
                     pbr.get('baseColorTexture'), pbr.get('metallicRoughnessTexture')):
            if info is not None:
                info['index'] += len(dest['textures'])
    for tex in src['textures']:
        tex['source'] += len(dest['images'])
        if 'sampler' in tex:
            tex['sampler'] += len(dest.get('samplers', []))
    if src.get('samplers'):
        dest.setdefault('samplers', []).extend(src['samplers'])
    dest['images'].extend(src['images'])
    dest['textures'].extend(src['textures'])
    for node in src['nodes']:
        if 'mesh' not in node:
            continue
        p = c.prim(node['mesh'])
        attrs = p['attributes']
        v,n,idx = f.batches[f.node,p['material']+len(dest['materials'])]
        f.texcoords[f.node,p['material']+len(dest['materials'])].extend(c.data(attrs['TEXCOORD_0']).tolist())
        idx.extend((c.data(p['indices'])+len(v)).tolist())
        v.extend(((c.data(attrs['POSITION'])+node.get('translation',0)) @ rotation*scale+pos).tolist())
        n.extend((c.data(attrs['NORMAL']) @ rotation).tolist())
    dest['materials'].extend(src['materials'])
    f.doc, f.blob = dest, blob


def shelves():
    rng = np.random.default_rng(411)
    cloth = [mat('Binding '+color,color,rough=.8) for color in
             ('30484b','8e4436','a57943','2f384b','944e3a','58634e','dbc79b')]
    paper = mat('Paper','e7d6b7',rough=.9)
    box(wood(),(4.38,1.10,8.65),(1.78,2.2,.032))
    for x in (3.51,4.38,5.25):
        box(wood(),(x,1.106,8.49),(.043,2.212,.32))
    for y in (.075,.55,.88,1.21,1.54,1.87,2.23):
        box(oak(),(4.38,y,8.49),(1.84,.04,.36))
    for x in (3.945,4.815):
        box(wood(),(x,.312,8.345),(.816,.425,.034))
        box(oak(),(x,.312,8.326),(.738,.35,.011))
        box(trim(),(x,.434,8.317),(.14,.013,.014))
        for row,y in enumerate((.57,.9,1.23,1.56,1.89)):
            stack = (row+(x>4))%3 == 0
            start = x-.397
            while start < x+(.04 if stack else rng.uniform(.19,.34)):
                w,h = rng.uniform(.025,.056),rng.uniform(.184,.28)
                z = rng.uniform(8.344,8.397)
                m = int(rng.choice(cloth))
                d.box(m,(start+w/2,y+h/2,z+.093),(w,h,.186),np.eye(3),.003,1)
                box(paper,(start+w/2,y+h+.0004,z+.095),(w-.007,.001,.169))
                for dy in (.025,h-.026,h-.036):
                    c.label(trim(),start+w/2,y+dy,z-.0005,w-.005,.003,yaw=pi)
                c.label(paper,start+w/2,y+h*.68,z-.0006,w*.6,.016,yaw=pi)
                start += w+.002
            if stack:
                for k in range(5):
                    p = (x+.238,y+.02+.04*k,8.47)
                    angle = rng.uniform(-.11,.11)
                    box(int(rng.choice(cloth)),p,(.248,.04,.178),angle)
                    box(paper,p,(.2486,.032,.17),angle)
    # A turned side table with a spread and a red ribbon.
    for a,b,r,s in [(0,.036,.16,.13),(.036,.105,.1,.036),(.105,.47,.036,.024),
                     (.47,.534,.024,.104),(.534,.57,.21,.21)]:
        tube(wood(),(5.12,a,7.53),(5.12,b,7.53),r,s)
    for side in (-1,1):
        p = (5.12,.599,7.53+side*.063)
        box(cloth[1],(5.12,.579,7.53+side*.063),(.19,.006,.134),tilt=-side*.11)
        box(paper,p,(.185,.033,.128),tilt=-side*.11)
        for k in range(17):
            box(black(),(5.05+k*.008,.616,7.53+side*.063),(.001,.0005,.089),tilt=-side*.11)
    box(cloth[1],(5.1,.612,7.53),(.213,.004,.007))


def reading_room():
    # The projecting bay has plaster under the old tiles. Continue the oak floor.
    floor = mat('Bay oak','efdcca',tex='plank_flooring_04_diff_2k.jpg')
    for i in range(6):
        box(floor,(4.575+.15*i,.002,7.35),(.149,.004,2.697))
    for w,l,y,m in [(1.26,1.83,.006,mat('Lagoon velvet','3c5754')),
                     (1.17,1.74,.01,mat('Twill ivory','d7b993')),
                     (1.14,1.71,.011,mat('Twill rust','aa5336')),
                     (1.02,1.59,.012,mat('Lagoon velvet','3c5754'))]:
        box(m,(4.22,y,7.295),(w,.009,l),radius=.004)
    shelves()
    # Pleated linen shade over a slender brass standard.
    def stem(m,y,h,r,s=None):
        tube(m,(4.02,y,6.3),(4.02,h,6.3),r,s)
    stem(black(),0,.027,.16,.145)
    stem(trim(),.027,.052,.11,.041)
    stem(trim(),.052,1.408,.013)
    stem(black(),1.18,1.37,.024)
    stem(mat('Lantern diffuser','ffecd0',emit=[1,.56,.236]),1.305,1.457,.059)
    t = np.linspace(0,tau,97)
    pleats = 1+.025*np.cos(48*t)
    shade = mat('Washed linen','f3cf96',emit=[.34,.138,.047])
    rings = []
    for y,r in [(1.218,.183),(1.58,.121)]:
        stem(trim(),y-.005,y+.005,r+.006)
        rings.append(np.stack((4.02+r*pleats*np.cos(t),np.full_like(t,y),
                               6.3+r*pleats*np.sin(t)),axis=-1))
    d.grid(shade,np.array(rings)[:,::-1])


def panorama():
    # One uninterrupted ridgeline behind three separate walnut mounts.
    rng = np.random.default_rng(42)
    paper = mat('Art paper','eed6ad')
    sky = mat('Ochre moon','cd633b')
    layers = [mat('Ink '+color,color,rough=.95) for color in
              ('c89771','968579','617c79','335958','1f4140')]
    for panel in (-1,0,1):
        z = 4.11+.805*panel
        box(wood(),(4.466,1.75,z),(.066,1.12,.74))
        box(c.white(),(4.431,1.75,z),(.009,1.074,.695))
        box(paper,(4.425,1.75,z),(.004,.925,.56))
        if not panel:
            tube(sky,(4.42,1.943,z+.071),(4.424,1.943,z+.071),.129,n=72)
        for i,m in enumerate(layers):
            x = 4.418-.002*i
            u = np.linspace(z-.28,z+.28,80)
            h = (1.827-i*.097+.109*np.sin(u*5+2*i)+.055*np.cos(u*11+4*i)
                 +.02*np.sin(u*23-.74*i)+rng.uniform(-.011,.011,len(u)))
            h = np.maximum(1.302,h)
            back = np.full_like(h,x)
            d.grid(m,np.array([np.stack((back,v,u),-1)
                               for v in (np.full_like(u,1.289),h)]))
        for j in range(13):
            center = z+rng.uniform(-.229,.229)
            height = rng.uniform(.06,.308)
            for level in range(3):
                y = 1.292+level*.24*height
                w = (.16-.036*level)*height
                c.quad(layers[-1],(4.408,y,center-w),(4.408,y,center+w),
                       (4.408,y+.535*height,center+.0002),(4.408,y+.535*height,center-.0002))


def sideboard():
    green = mat('Fir green','3a5550')
    leather = mat('Leather','9f5d37',rough=.79)
    for x in (4.065,4.382):
        for z in (3.014,4.11,5.206):
            tube(wood(),(x,0,z),(x,.219,z),.023,.034)
            tube(trim(),(x,0,z),(x,.036,z),.024,.026)
    box(wood(),(4.25,.482,4.11),(.427,.60,2.4))
    box(oak(),(4.228,.803,4.11),(.49,.042,2.44),radius=.009)
    for s in (-1,1):
        z = 4.11+s*.787
        box(oak(),(4.026,.482,z),(.036,.556,.756))
        for j in range(24):
            box(wood(),(4.005,.482,z+(j-11.5)*.031),(.016,.54,.014))
        tube(trim(),(4.012,.618,z-s*.301),(3.972,.618,z-s*.301),.014,.021)
    for i in range(3):
        y = .292+.19*i
        box(green,(4.018,y,4.11),(.038,.182,.797))
        box(trim(),(3.987,y,4.11),(.032,.014,.153))
    # A leather-clad field camera, rangefinder, shutter dial and focus rings.
    box(black(),(4.218,.899,3.396),(.092,.15,.227))
    box(leather,(4.218,.894,3.396),(.096,.099,.23))
    box(c.steel(),(4.218,.966,3.396),(.095,.027,.23))
    box(black(),(4.213,.986,3.409),(.08,.032,.066))
    for z in (3.32,3.478):
        tube(black(),(4.216,.974,z),(4.216,.998,z),.022)
    for j,r in enumerate((.059,.054,.056,.055,.056,.054,.056,.054,.056,.050)):
        tube(black() if j!=2 else trim(),(4.18-.012*j,.897,3.411),(4.168-.012*j,.897,3.411),r)
    tube(mat('Lens','253845',.59,.094),(4.06,.897,3.411),(4.055,.897,3.411),.045)
    # A flask with a cork stopper and a pair of enamel cups.
    for y,h,r,m in [(.824,1.086,.066,green),(1.086,1.115,.063,c.steel()),
                    (1.115,1.148,.048,oak()),(.824,.84,.067,c.steel())]:
        tube(m,(4.289,y,4.915),(4.289,h,4.915),r)
    for z in (4.72,5.048):
        tube(c.white(),(4.122,.824,z),(4.122,.924,z),.05,.056)
        tube(black(),(4.122,.924,z),(4.122,.926,z),.056)
        c.line(c.white(),.006,(4.122,.91,z-.052),(4.122,.91,z-.082),
               (4.122,.85,z-.082),(4.122,.85,z-.05))
    panorama()


def library():
    c.begin()
    sideboard()
    reading_room()
    d.finishes()
    place('furniture/armchair',(4.785,.012,6.71),-.91,.76)
    place('props/plant-tall',(3.79,.0165,7.94),.09,.97)
    assert all(t.get('sampler', -1) < len(f.doc.get('samplers', [])) for t in f.doc['textures'])
    for (node,m),(v,n,idx) in f.batches.items():
        assert len(v)==len(n)==len(f.texcoords[node,m])
        assert np.min(idx)>=0 and np.max(idx)<len(v)
        assert np.isfinite(v).all() and np.isfinite(n).all()
        x,y,z = np.asarray(v).T
        assert np.all((z<5.88) | ((x>3.37)&(x<5.4)&(z>=6)&(z<8.7))), m
    f.save('house/library')


if __name__ == '__main__':
    deck()
    library()
