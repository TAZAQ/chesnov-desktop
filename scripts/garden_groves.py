"""Bake after garden_detail.py and lake.py. Distances in metres, Z towards the porch."""
from math import cos, sin, tau
import random

import numpy as np
import garden_detail as garden
import lake
from lake import c, f, mix, smooth


def pads(x, z):
    return np.minimum.reduce([
        np.maximum(abs(x-8.85)-2.40, abs(z+3.85)-2.45),
        np.maximum(abs(x-5.475)-1.075, abs(z+3.85)-.90),
        np.maximum(abs(x+7.95)-2.65, abs(z+12.50)-2.30),
        np.maximum(abs(x+4.40)-1., abs(z+11.48)-.97)])


def spur(x, z):
    return np.maximum(abs(x+2.42)-.98, abs(z+11.48)-(.59+.23*smooth(0., .62, -x-2.78)))


def kitchen_walk(x,z):
    line = [(6.16,1.757),(9.5,-.5),(11.72,-.66),(11.72,-7),(7.5,-7.3),(5.09,-7.21)]
    d = np.inf
    for (a,b),(u,v) in zip(line,line[1:]):
        dx,dz = u-a,v-b
        t = np.clip(((x-a)*dx+(z-b)*dz)/(dx*dx+dz*dz),0,1)
        d = np.minimum(d,np.hypot(x-a-dx*t,z-b-dz*t))
    return d


def grade(x, z):
    # Keep the south bend of the old path and the east edge of the fork intact.
    reach = np.where(x < 0,1.77-.85*smooth(-6.3,-4.7,x),1.77)
    east = np.maximum(abs(x-11.56)-.16,abs(z+3.85)-3.17)
    return 1.-np.minimum(smooth(.24,reach,pads(x,z)),smooth(.21,1.61,east))


def ground():
    d = f.doc
    for i in range(len(d["meshes"])):
        x,y,z = c.vertices(i).T
        h = grade(x,z)
        if not h.any():
            continue
        normal = c.data(c.prim(i)["attributes"]["NORMAL"])
        # Product rule for the slope of the blended ground, shared across tile seams.
        n = normal / normal[:,1:2].clip(.1)
        for axis,dx,dz in [(0,.01,0),(2,0,.01)]:
            dh = (grade(x+dx,z+dz)-grade(x-dx,z-dz))/.02
            n[:,axis] = n[:,axis]*(1-h) + (y+.52)*dh
        normal[h>0] = garden.unit(n[h>0])
        y[:] = mix(y,-.52,h)
        c.bounds(i)


def walk_grid():
    grid = lake.assets/"garden.bin"
    b = np.fromfile(grid,[("y","<i2"),("flags","u1")]).reshape(701,481)
    z,x = np.indices(b.shape)/20 - np.array([23,12])[:,None,None]
    z += 3.2*np.clip((z-.6)/4.9,0,1)
    h,flags = b["y"],b["flags"]
    new = (spur(x,z)<=0) & (flags & 1 == 0)
    flags[(pads(x,z)<.31) | (spur(x,z)<.19)] &= 1
    flags[(kitchen_walk(x,z)<.49)&(x<=11.95)] = 0
    paved = flags & 1 != 0
    h[~paved] = np.rint(mix(h,-520,grade(x,z))[~paved])
    h[new] += np.rint(45*smooth(-3.40,-3.04,x[new])).astype("i2")
    flags[new] = 1
    gate = (x>=-5.30)&(x<=-1.30)&(abs(z+11.48)<.46)
    assert not (flags[gate]&2).any()
    assert (h[(abs(x+3.4)<.001)&(abs(z+11.48)<.97)]==-520).all()
    assert not (flags[pads(x,z)<0]&2).any()
    assert not (flags[kitchen_walk(x,z)<.21]&2).any()
    b.tofile(grid)


def lane(soil):
    # Use the gravel ribbon's very own rim as the last row of the side path.
    rim = c.vertices(3).reshape(-1,7,3)[290:306,0].copy()
    t = np.linspace(0,1,18)[:,None]
    x = mix(-3.43,rim[:,0],t)
    z = mix(-11.48+np.linspace(.82,-.82,len(rim)),rim[:,2],smooth(0,.64,t))
    y = soil(x.ravel(),z.ravel()).reshape(x.shape)
    y += .003 + .014*smooth(0,.3,t)
    y = mix(y,rim[:,1],smooth(.72,1,t))
    p = np.stack([x,y,z],axis=-1)
    p[-1] = rim
    n = garden.unit(np.cross(np.gradient(p,axis=0),np.gradient(p,axis=1)))
    tint = np.array([.56,.55,.51])*(1+.13*np.sin(9*x+12*z))[...,None]
    tint[:,[0,-1]] *= .67
    lake.place(lake.mesh("Bathhouse gravel",1,garden.grid(x.shape),POSITION=p.reshape(-1,3),
                         NORMAL=n.reshape(-1,3),TEXCOORD_0=p[:,:,[0,2]].reshape(-1,2)*[1.14,-1.14],
                         COLOR_0=tint.reshape(-1,3)))
    # Continue the original bevelled sandstone, opening a gap in the old curb.
    for i,stride in [(0,360),(1,168)]:
        attrs,tri = garden.source(i)
        vertices = attrs["POSITION"]
        count = len(vertices)//(stride+1)
        centers = vertices[-count:]
        assert count*(stride+1)==len(vertices)
        if i==0:
            loc = [(-3.12,-11.47),(-2.66,-11.50),(-2.17,-11.45)]
            src = [57,56,59]
        else:
            gap = (abs(centers[:,0]+1.92)<.37)&(abs(centers[:,2]+11.48)<.53)
            c.remove(i,np.r_[np.repeat(gap,stride),gap])
            loc = [(a,-11.48+sign*(.59+.23*smooth(0,.62,-a-2.78)))
                   for sign in (-1,1) for a in np.arange(-3.31,-2.14,.24)]
            src = range(170,170+len(loc))
        parts,faces = [],[]
        for j,(k,(a,b)) in enumerate(zip(src,loc)):
            select = np.r_[np.arange(k*stride,(k+1)*stride),count*stride+k]
            subset = {key:v[select] for key,v in attrs.items()}
            q = subset["POSITION"]
            q -= centers[k]
            # Turn the slab from the northbound path onto the spur.
            for vec in (q,subset["NORMAL"]):
                vec[:,[0,2]] = vec[:,[2,0]]*[-1,1]
            q[:,0] *= (.44 if i==0 else .253)/np.ptp(q[:,0])
            q[:,1] += soil(np.array([a]),np.array([b]))[0]+(.045 if i==0 else .061)
            q[:,0] += a
            q[:,2] += b
            parts.append(subset)
            face = tri[(tri[:,0]//stride==k) | (tri[:,0]==select[-1])]
            faces.append(np.searchsorted(select,face)+j*len(select))
        attrs = {key:np.vstack([part[key] for part in parts]) for key in attrs}
        lake.place(lake.mesh("Bathhouse "+("edging" if i else "slabs"),0,np.vstack(faces),**attrs))


def world(node, mesh):
    p = np.vstack([c.data(p["attributes"]["POSITION"]) for p in f.doc["meshes"][mesh]["primitives"]])
    x,y,z = (p*node["scale"]).T
    _,s,_,w = node["rotation"]
    return np.array([x*(1-2*s*s)+z*2*s*w, y, z*(1-2*s*s)-x*2*s*w]).T+node["translation"]


def broadleaves():
    # Reuse the shore's twig geometry, with the original garden leaf atlas.
    dest = f.doc,f.blob
    src = c.raw("nature/lake-shore")
    models = [(m["name"],[({key:c.data(k).copy() for key,k in p["attributes"].items()},
                          c.data(p["indices"]).copy()) for p in m["primitives"]])
              for m in src["meshes"] if m["name"].startswith(("Aspen ","Silver birch "))]
    f.doc,f.blob = dest
    assert len(models)==6
    for _,parts in models:
        # The old pine origins include sunken roots. Continue the first bark
        # ring below the steep side of the slope without lowering any branches.
        root = parts[0][0]["POSITION"][:16:2]
        assert abs(root[:,1]).max()<.03
        root[:,1] -= .45
    bark = lake.put("materials",dict(name="Dark bark",pbrMetallicRoughness=dict(metallicFactor=0,roughnessFactor=.94)))
    return [lake.put("meshes",dict(name=name,primitives=[lake.primitive(mat,ix,**attrs)
                for (attrs,ix),mat in zip(parts,[bark,4])])) for name,parts in models]


def trees(soil):
    models = broadleaves()
    rng = random.Random(18349)
    nodes = f.doc["nodes"]
    for trunk,crown in zip(nodes[::2],nodes[1::2]):
        if "mesh" not in trunk:
            continue
        x,y,z = trunk["translation"]
        if pads(x,z)<.86 or kitchen_walk(x,z)<.62:
            trunk.pop("mesh")
            crown.pop("mesh")
            continue
        if grade(x,z)>0:
            for node in (trunk,crown):
                node["translation"][1] = soil(np.array([x]),np.array([z]))[0]-.17
        # Birch colonises the sunny western edge and the rise by the gazebo.
        # Denser patches of aspen alternate with groups of old Scots pines.
        wave = sin(.25*x+.12*z)+.61*cos(.32*z-.14*x)+.38*sin(.71*x+.53*z)
        patch = cos(.44*x-.18*z)+.66*sin(.49*z+.23*x)
        near = max(abs(x),abs(z))<22
        chance = (.42 if near else .19)+.30*wave+.15*patch
        i = trunk["mesh"]
        if abs(x-7.3)<.01 and abs(z+.20)<.01:
            # Keep the songbird's perch above the kitchen bypass.
            trunk.update(mesh=16,scale=[.62,.93,.62])
            crown.update(mesh=17,scale=[.62,.93,.62])
        elif i not in (56,58,60,62) and rng.random()<chance:
            birch = patch+rng.uniform(-.45,.45)>.16
            variant = models[3*birch+rng.randrange(3)]
            sx,sy,sz = trunk["scale"]
            height = sy*rng.uniform(1.02,1.52)
            width = sx*rng.uniform(.77,1.04)
            trunk.update(mesh=variant,scale=[width,height,width])
            trunk["name"] = f.doc["meshes"][variant]["name"]+" "+trunk["name"].split()[-1]
            crown.pop("mesh")
        # A few light trunks catch the sun at the edge facing the terrace.
        if (round(x,2),round(z,2)) in [(1.28,-14.48),(3.51,-15.46),(-7.25,-3.86)]:
            variant = models[3+i%3]
            trunk.update(mesh=variant,scale=[.72,1.13,.72])
            trunk["name"] = f.doc["meshes"][variant]["name"]+" "+trunk["name"].split()[-1]
            crown.pop("mesh",None)
        if pads(x,z)<5:
            for _ in range(7):
                a,h,b = np.vstack([world(n,n["mesh"]) for n in (trunk,crown) if "mesh" in n]).T
                if not (((pads(a,b)<.61)&(h<5.4)) | ((kitchen_walk(a,b)<.47)&(h<2.1))).any():
                    break
                for n in (trunk,crown):
                    n["scale"][0] *= .84
                    n["scale"][2] *= .84
            else:
                trunk.pop("mesh")
                crown.pop("mesh",None)


def clear(name,soil,old):
    for node in f.doc["nodes"]:
        if "mesh" not in node:
            continue
        i = node["mesh"]
        x,y,z = node.get("translation",[0,0,0])
        if x or y or z:
            if pads(x,z)>4 and spur(x,z)>3:
                continue
            a,_,b = world(node,i).T
            if (np.minimum(pads(a,b),spur(a,b))<.10).any() or (kitchen_walk(a,b)<.41).any():
                node.pop("mesh")
            elif grade(x,z)>0:
                q = np.array([x]),np.array([z])
                node["translation"][1] += float((soil(*q)-old(*q))[0])
            continue
        x,y,z = c.vertices(i).T
        if name=="windthrow":
            # Keep complete logs on the far side of the three tile seams.
            if i in (3,5,12,28):
                cuts = {3:27,5:14,12:115,28:26}
                mask = np.arange(len(x))<cuts[i]
                c.remove(i,~mask if i==3 else mask)
            elif (pads(x,z)<1.50).any():
                node.pop("mesh")
            continue
        m = grade(x,z)>0
        if m.any():
            y[m] += soil(x[m],z[m])-old(x[m],z[m])
            c.bounds(i)
        mask = np.minimum(pads(x,z),spur(x,z))<.09
        if name=="flowers" and f.doc["meshes"][i]["name"].startswith("Wild rose"):
            mask |= kitchen_walk(x,z)<.49
        if mask.any():
            c.remove(i,mask)


def undergrowth(soil):
    rng = random.Random(6941)
    # Separate islands of shrubs, woodland grass and shaded fern colonies.
    for x,z,kind in [(-7.3,-8.93,2),(-5.3,-15.99,0),(-8.3,-16.46,2),(-6.9,-1.6,2),
                     (3.4,-16.6,0),(5.5,-18.3,2),(8.7,-7.95,2),(6.13,-6.98,5),
                     (7.5,.04,5),(-3.5,-12.97,5),(-3.39,-10.28,5)]:
        for _ in range(13 if kind else 4):
            a,b = rng.gauss(x,.48),rng.gauss(z,.32)
            if pads(a,b)<.55 or spur(a,b)<.41 or kitchen_walk(a,b)<.84 or (a<0 and a>-6.7 and b>-10.25):
                continue
            scale = rng.uniform(.53,.87) if not kind else rng.uniform(.73,1.53)
            y = soil(np.array([a]),np.array([b]))[0]
            model = rng.randrange(kind,kind+(3 if kind else 2))
            lake.place(model,a,y-.024,-b,rng.uniform(0,tau),scale,scale,scale)


def bake():
    old = garden.garden_soil()
    soil = old
    for name in ("ground","paths","trees","understory","rocks","flowers","windthrow"):
        stem = "nature/"+name
        doc = c.raw(stem)
        if doc["asset"]["extras"].get("groves"):
            continue
        if name=="ground":
            ground()
            walk_grid()
        elif name=="paths":
            lane(soil)
        elif name=="trees":
            trees(soil)
        else:
            clear(name,soil,old)
            if name=="understory":
                undergrowth(soil)
        doc["asset"]["extras"]["groves"] = True
        f.save(stem)
        print(stem,len(f.blob))
        if name=="ground":
            soil = garden.garden_soil()


if __name__=="__main__":
    bake()
