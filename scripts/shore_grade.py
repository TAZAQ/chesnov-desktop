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
    rear -= 1.90*smooth(8.42,9.75,u)
    side = 10.95 + .36*np.sin(.89*v) + .29*np.cos(1.33*v) - .017*(v-2)**2
    side += .78*smooth(0.,7.,u)
    main = 1.-smooth(-.53,.53,np.maximum(v-rear,abs(u)-side))
    # A tongue of sand connects the cookout to the foot of the stairs.
    return np.maximum(main,cookout_path(x,z))

def height(x,z):
    x,z = np.broadcast_arrays(np.asarray(x,float), np.asarray(z,float))
    v = z+18.5
    a = strand(x-DX)-(DZ-z)
    # At high water the existing boats and pier stay where they were.
    wet = -5.4+a*(.16+.023*np.cos(.58*(x-DX)-.25*(DZ-z)))
    h = mix(wet,-5.4+.126*v,smooth(3.6,9.5,v))
    h += .013*np.sin(2.8*x+1.84*z)+.011*np.sin(.77*x-2.27*z)
    # Grass bank under the exposed posts, soft at both ends.
    t = np.clip((z+8.05)/6.36,0.,1.)
    rise = .26*t+.74*t*t*(3.-2.*t)
    forest = -.52+.052*np.sin(x*.81+z*.84)+.036*np.sin(1.37*z-1.6*x)
    h = mix(h,forest,rise)
    h += (.19*np.sin(.91*x-.54*z)+.085*np.sin(x*2.7+z*2.1)+.22*np.cos(x*.45+z))*np.sin(t*np.pi)**2
    h += smooth(9.4,16.,abs(x+2.5))*smooth(1.,11.,v)*(.87+.61*np.sin(.57*x-.47*z)+.35*np.cos(1.21*z))
    # Cut the cookhouse into the bank at the half landing.
    h = mix(h,-2.58,patch(x,z,-17.92,-13.,-8.06,-2.94,1.93))
    # Shelter the treads from the hillside. Finish the sand flush with the bottom riser.
    h = mix(h, -2.40 + .61818*(x+10.),patch(x,z,-11.59,-6.7,-4.72,-3.14,1.15))
    h = mix(h, -2.04 + .61818*(z+4.7) - .32,patch(x,z,-11.54,-9.93,-7.95,-4.7,1.16))
    h = mix(h,-2.41,patch(x,z,-11.62,-10.,-4.72,-3.14,.86))
    # Continue the diagonal of the flight underneath the return landing.
    # At the outer edge it meets the stone apron, at the other the sand.
    bank = mix(-4.33, -2.58, smooth(-11.58,-13.,x))
    bank = mix(bank,-2.42,smooth(-7.88,-4.76,z))
    h = mix(h,bank,patch(x,z,-13.07,-11.53,-7.79,-4.81,1.80)*smooth(-11.38,-11.60,x))
    h = mix(h,-4.08,patch(x,z,-11.52,-9.97,-8.16,-7.97,.45))
    # Rear foundations stand on soil. Let the forward edges project on posts.
    for x0,x1,z0,z1 in [(-4.82,4.82,-2.08,4.5),(6.24,11.92,-3.85,-.28)]:
        h = mix(h,-.54,patch(x,z,x0,x1,z0,z1,1.58))
    h = mix(h,-.58,patch(x,z,-6.71,-4.35,-4.89,-2.14,1.25))
    h = mix(h,-.59,patch(x,z,4.34,6.6,-4.79,-2.9,1.05))
    a,b = rim()[:2]
    return mix(h,np.interp(x,a,b),smooth(3.65,SEAM,z))

def grade(x,d,old):
    # Data north of the shallows is shared with the original lake.
    x,z = x+DX,DZ-d
    alpha = smooth(-14.,-11.,z)*np.maximum(1.-smooth(20.,27.,abs(x+2.5)),smooth(1.,SEAM,z))
    h = mix(old,height(x,z),alpha)
    # Keep the paving above soil. Meet it flush on the beach side, then
    # fall back to the original waterline before the paddleboard and skiffs.
    apron = patch(x,z,-19.50,-12.92,-15.41,-10.89,2.24)
    apron *= smooth(-16.09,-15.41,z)
    bed = -4.59+.07*np.maximum(smooth(-13.35,-13.,x),smooth(-15.08,-15.40,z))
    return mix(h,bed,apron)
