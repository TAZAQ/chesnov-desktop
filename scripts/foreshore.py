"""Join the garden behind the cottage to the beach. Run after the original garden and lake."""
import json
from math import cos, sin, radians, degrees
import numpy as np
import lake as L
from lake import c, f
import shore_grade as site
from shore_grade import DX, DZ


def height(x,z):
    a,d = x-DX,DZ-z
    return site.grade(a,d,L.surface(a,d,L.trail(a,d)))


def terrain():
    # Keep the original buffers for the garden builders, draw only the rear slope.
    d = c.raw("nature/ground")
    row = site.rim()[2,0]
    for i in range(len(d["meshes"])):
        p = c.vertices(i)
        if p[:,2].max() < row+.001:
            continue
        if p[:,2].min() < row-.001:
            c.remove(i,p[:,2]<row-.001)
    d["scenes"][0]["nodes"] = [i for i,n in enumerate(d["nodes"])
                                if "mesh" in n and c.vertices(n["mesh"])[:,2].max()>row+.001]
    f.save("nature/ground")
    L.rng.seed(4656)
    c.begin()
    for cache in [L.texture, L.material, L.template]:
        cache.cache_clear()
    L.foliage(True)
    L.granite()
    L.deciduous_groves()
    L.heath(True)
    L.jetty()
    L.reeds()
    L.shingle(True,True)
    L.grasses(True)
    # The upper bank is planted separately by shore_groves. Leave its
    # camera corridors unbroken by the last rows of the former hillside.
    kept=[]
    for node in f.doc["nodes"]:
        if "translation" in node:
            x,y,z = node["translation"]
            if (z+DZ > -14.05 and -25.5 < x+DX < 19.5) or (z+DZ > -18. and -23 < x+DX < -11):
                continue
        elif node["name"].startswith("Buttress roots"):
            continue
        kept.append(node)
    f.doc["nodes"]=kept
    f.doc["scenes"][0]["nodes"]=list(range(len(kept)))
    L.ground(True,True)
    L.ridge(True)
    # The pier is built with batched timbers. Place these nodes with the bank.
    f.flush_meshes()
    for node in f.doc["nodes"]:
        x,y,z=node.get("translation",[0,0,0])
        node["translation"]=[x+DX,y,z+DZ]
    f.save("nature/lake-shore")
    grid()


def grid():
    x,z = np.meshgrid(np.arange(361)*.1-20, 5.4-np.arange(275)*.1)
    h = height(x,z)
    a,d=x-DX,DZ-z
    sand = site.cover(x,z,L.smooth(1.046,.826,L.cove(a,d)))
    open_sand = (sand>.24) & (h>L.WATER+.055) & (z< -7.8)
    open_sand &= ~((abs(x+10.75)<.99) & (z> -9.60))
    open_sand |= (abs(x+10.75)<.69) & (abs(z+9.84)<.35)
    open_sand |= (x>=-13.05)&(x<=-10.60)&(z>=-15.35)&(z<=-11.18)
    # Keep one shared row at the lip. The runtime rounds to the nearest grid sample.
    open_sand &= ~((x < -13.05)&(z >= -15.35)&(z <= -10.95))
    b = np.empty(x.shape,dtype=[('h','<i2'),('fl','u1')])
    b['h']=np.rint(h*1000)
    b['fl']=open_sand
    b.tofile(L.assets/'lake.bin')


def layout():
    def read(stem):
        return {p["id"]:p for p in json.loads((c.root/(stem+".json")).read_text('utf-8-sig'))}
    def write(stem,parts,compact):
        sep=(',',':') if compact else (', ',': ')
        path=c.root/(stem+'.json')
        path.write_text('[\n  '+',\n  '.join(json.dumps(p,separators=sep) for p in parts.values())+'\n]\n',encoding='utf-8',newline='\n')
    def shift(item, delta, yaw=0):
        a,b,d=delta
        x,y,z=item['at']
        t=radians(yaw)
        item['at']=[round(a+x*cos(t)+z*sin(t),6),round(b+y,6),round(d+z*cos(t)-x*sin(t),6)]
        item['yaw']=round((item['yaw']+yaw+180)%360-180,6)
    items=read("layout")
    if items['banya']['yaw']==0:
        for i in ('banya','bath','banya-door','shower-door','steam-door'):
            shift(items[i],(1.2,.12,-15.2),180)
    if items['cookhouse']['yaw']==0:
        for i in ('cookhouse','kitchen'):
            shift(items[i],(-6.55,-2.04,-9.35),180)
    if items['forest-pavilion']['yaw']==0:
        ang = 180+degrees(.56)
        origin = dict(at=[6.7,0,-13.42],yaw=0)
        shift(origin,(0,0,0),ang)
        delta=np.array([-14.19,-4.124,-12.50])-origin['at']
        for k in ('forest-pavilion','barbecue','rack','lantern-5',*[f'table-{i}' for i in range(5)]):
            shift(items[k],delta,ang)
    # Keep the grill and log store on the original paving. Move the
    # pavilion, its pendant and the contents of the table as one.
    delta = -11.15 - items['lantern-5']['at'][2]
    for k in ('forest-pavilion','lantern-5',*[f'table-{i}' for i in range(5)]):
        shift(items[k],(0,0,delta))
    # Offset the hinge into the room so the door folds back against the window.
    leaf=items['cookhouse-door']
    a=radians(14)
    leaf['yaw']=14
    leaf['at']=[-13.163-.093*cos(a)-.585*sin(a),-2.029,-6.085+.093*sin(a)-.585*cos(a)]
    for k in ('door','hall','entrance','clothes','library-door','forest-paths','forest-trail'):
        items.pop(k,None)
    items['sandals']['at']=[1.79,.001,-2.536]
    items['sandals']['yaw']=round(180-degrees(.11),5)
    items['slider-left']['at'][0]=-2.220
    items['slider-right']['at'][0]=2.220
    # Rotate the open leaf around its actual pin, just proud of the casing.
    leaf=items['bedroom-door']
    a=radians(leaf['yaw'])
    leaf['at']=[-2.55+.043*cos(a)-.558*sin(a),.018,5.034-.043*sin(a)-.558*cos(a)]
    leaf['body']['size'][0]=.053
    items['plant-5']['at']=[-5.82,0,-2.52]
    items['lantern-4']['at']=[-5.27,0,-4.50]
    write("layout",items,True)
    beach=read('beach')
    if beach['sunbed']['at'][2]<-30.:
        for p in beach.values():
            if 'parent' not in p:
                shift(p,(DX,0,DZ))
    beach['beacon-post']['at']=[-9.2,round(float(height(-9.2,-9.88)),4),-9.88]
    beach['paddleboard']['at']=[-14.12,round(float(height(-14.12,-16.83)),4),-16.83]
    write('beach',beach,False)


if __name__=="__main__":
    layout()
    terrain()
