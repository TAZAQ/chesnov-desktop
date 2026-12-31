"""Lakeside courtyard. All arguments here are in WORLD metres (+z inland)."""
from functools import lru_cache
import numpy as np
from lake import smooth, mix, f, strand

DX, DZ = -5.15, 31.37
PIER = -2.50
SEAM = 5.3939

@lru_cache(maxsize=1)
def rim():
    # Retain exactly one original contour around the back of the house.
    doc, buf = f.read('nature/ground')
    row = []
    for m in doc['meshes']:
        p = m['primitives'][0]['attributes']
        a = doc['accessors'][p['POSITION']]
        if a['min'][2] > SEAM+.01 or a['max'][2] < SEAM-.01:
            continue
        def read(id):
            a = doc['accessors'][p[id]]
            v = doc['bufferViews'][a['bufferView']]
            n = int(a['type'][-1])
            return np.frombuffer(buf,'<f4',n*a['count'],v['byteOffset']).reshape((-1,n))
        verts = np.column_stack([read(k) for k in ('POSITION','COLOR_0','TEXCOORD_0')])
        row.append(verts[abs(verts[:,2]-SEAM)<.001])
    return np.unique(np.vstack(row),axis=0).T

def patch(x,z,x0,x1,z0,z1,fade):
    r = np.hypot(np.maximum(0,np.maximum(x0-x,x-x1)),np.maximum(0,np.maximum(z0-z,z-z1)))
    return 1.-smooth(0.,fade,r)

def cookout_path(x,z):
    shore = patch(x,z,-15.60,-10.65,-17.48,-15.71,.96)
    return np.maximum(shore,patch(x,z,-13.14,-10.60,-15.65,-11.24,.91))

def sand(x,z):
    # A scalloped upper edge behind the loungers, wider at the foot of the stairs.
    u = PIER - x
    v = z+18.5
    rear = 10.5 + .21*np.sin(1.58*u) - .42*np.sin(.89*u) + .18*(np.cos(2.3*u)-1)
    rear = mix(rear,10.75,smooth(6.,7.75,u))
    # End the sand before the projecting landing. Its steep bank carries ferns.
    rear -= .066*np.maximum(-u-3.1,0)**2 + .9*np.maximum(u-8.8,0)**2
    rear -= 1.80*smooth(4.5,7.59,u) + .36*smooth(8.42,9.75,u)
    side = 10.95 + .36*np.sin(.89*v) + .29*np.cos(1.33*v) - .017*(v-2)**2
    side += .78*smooth(0.,7.,u)
    main = 1.-smooth(-.53,.53,np.maximum(v-rear,abs(u)-side))
    # A tongue of sand connects the cookout to the foot of the stairs.
    return np.maximum(main,cookout_path(x,z))

def cover(x,z,original):
    # Both shores describe the same dry sand. Blending their *masks* at
    # the old upper beach edge left a ribbon of transparent soil across it.
    return np.maximum(original*(1.-smooth(-14.,-10.4,z)),
                      sand(x,z)*smooth(-18.35,-16.87,z))

def height(x,z):
    x,z = np.broadcast_arrays(np.asarray(x,float), np.asarray(z,float))
    v = z+18.5
    a = strand(x-DX)-(DZ-z)
    # At high water the existing boats and pier stay where they were.
    wet = -5.4+a*(.16+.023*np.cos(.58*(x-DX)-.25*(DZ-z)))
    h = mix(wet,-5.4+.126*v,smooth(3.6,9.5,v))
    h += .013*np.sin(2.8*x+1.84*z)+.011*np.sin(.77*x-2.27*z)
    # One continuous bank behind the sand. The timber trestles follow
    # the ground, so no steep raised pads are needed under the bridges.
    t = np.clip((z+8.20)/6.92,0.,1.)
    rise = .18*t+.82*t*t*(3.-2.*t)
    forest = -.54+.052*np.sin(x*.81+z*.84)+.036*np.sin(1.37*z-1.6*x)
    h = mix(h,forest,rise)
    h += (.13*np.sin(.91*x-.54*z)+.039*np.sin(x*2.7+z*2.1)+.14*np.cos(x*.45+z))*np.sin(t*np.pi)**2
    h += smooth(11.,17.,abs(x+2.5))*smooth(1.,11.,v)*(.73+.41*np.sin(.57*x-.47*z)+.23*np.cos(1.21*z))
    # Broad hollow behind the kitchen. Start the fall below its front
    # wall, carrying the sill on piles instead of a rectangular soil plug.
    hollow = patch(x,z,-17.85,-10.,-7.65,-2.83,5.25)
    shelf = mix(-4.58,-2.585,smooth(-10.20,-6.12,z))
    shelf += .095*np.sin(x*.83-z*.47)*smooth(-2.87,.70,z)
    h = mix(h,shelf,hollow)
    # A gentle diagonal bank under the upper run. Cap the ground short
    # of the treads to leave room for their framing and the full landing.
    slope = -2.58+.59*np.clip(x+10.0,0.,3.3)
    h = mix(h,slope,patch(x,z,-10.0,-6.68,-4.75,-3.14,2.38))
    h = mix(h,-2.58,patch(x,z,-13.1,-9.98,-6.35,-3.11,1.65))
    run = np.clip((-6.35-z)/3.3,0.,1.)
    stairs = -2.58-1.50*run-.20*np.sin(run*np.pi)
    h = mix(h,stairs,patch(x,z,-11.55,-9.96,-9.65,-6.35,1.78))
    # Ease the toe of the bank to meet the sand beside the lower flight.
    foot = -4.08+.100*(z+9.65)
    h = mix(h,foot,patch(x,z,-9.79,-7.12,-9.99,-9.31,1.78))
    # The upper sand is nearly flat at the last riser.
    h = mix(h,-4.08,patch(x,z,-11.5,-10.,-9.76,-9.61,1.32))
    h = mix(h,-.54,patch(x,z,-4.72,4.72,-1.98,4.5,2.00))
    h = mix(h,-.56,patch(x,z,6.45,11.86,-2.45,-.28,2.53))
    a,b = rim()[:2]
    return mix(h,np.interp(x,a,b),smooth(3.65,SEAM,z))

def grade(x,d,old):
    # Data north of the shallows is shared with the original lake.
    x,z = x+DX,DZ-d
    alpha = smooth(-17.,-13.,z)*np.maximum(1.-smooth(20.,27.,abs(x+2.5)),smooth(1.,SEAM,z))
    h = mix(old,height(x,z),alpha)
    # Keep the paving above soil. Meet it flush on the beach side, then
    # fall back to the original waterline before the paddleboard and skiffs.
    apron = patch(x,z,-19.50,-12.92,-15.41,-10.89,2.24)
    apron *= smooth(-16.09,-15.41,z)
    bed = -4.59+.07*np.maximum(smooth(-13.35,-13.,x),smooth(-15.08,-15.40,z))
    step = patch(x,z,-15.71,-12.97,-11.,-9.55,1.26)
    return mix(h,bed,np.maximum(apron,step))
