"""After library.py, open the reading nook and make the terrace the only entrance."""
import numpy as np
import cottage as c
from cottage import f
from exterior_detail import fixing


def cut(i, mask):
    # Keep whole pieces and tighten the GLB bounds to the surviving geometry.
    p = c.prim(i)
    tri = c.data(p['indices']).reshape(-1, 3)
    drop = mask[tri]
    assert drop.all(1).any() and np.array_equal(drop.any(1), drop.all(1))
    c.remove(i, mask)
    idx = c.data(p['indices'])
    used, remap = np.unique(idx, return_inverse=True)
    idx[:] = remap.reshape(idx.shape)
    f.doc['accessors'][p['indices']].update(min=[0], max=[len(used)-1])
    for a in p['attributes'].values():
        rows = c.data(a)[used]
        c.data(a)[:len(rows)] = rows
        attr = f.doc['accessors'][a]
        attr['count'] = len(rows)
        if 'min' in attr:
            attr.update(min=rows.min(0).tolist(), max=rows.max(0).tolist())


def shell():
    # Keep only the house plinth, dropping the porch and any old terrace piers.
    z = c.vertices(12)[:,2]
    cut(12, (z < -2.15) | (z > 8.82))
    assert len(c.vertices(12)) == 48
    # Extend the TV wall as one run of brick, keeping its texel density.
    cut(11, c.vertices(11)[:,2] > 8.6)
    f.doc['nodes'][11]['name'] = f.doc['meshes'][11]['name'] = 'Clerestory masonry'
    wall = c.vertices(2)[:24,0]
    assert np.allclose([wall.min(),wall.max()], [-4.5,1.74])
    wall[wall > 0] = 5.4
    u = c.data(c.prim(2)['attributes']['TEXCOORD_0'])[:24,0]
    u[u > 1] *= 9.9/6.24
    c.bounds(2)
    # Return the east skirting around the projecting bay.
    end = c.vertices(3).reshape(-1,384,3)[4,:,2]
    end[end > 5.89] += .1
    if not f.doc['asset']['extras'].get('rebated'):
        track()


def roof():
    # Run the cut boards and battens all the way to the sill. Only the
    # long faces use vertical UVs, the end-grain caps keep their charts.
    boards = c.vertices(0).reshape(-1,48,3)[368:383]
    assert np.allclose(boards[:,:,1].min(1),2.48) and boards[:,:,2].min() > 8.9
    uv = c.data(c.prim(0)['attributes']['TEXCOORD_0']).reshape(-1,48,2)[368:383]
    uv[:,:32,1] -= (boards[:,:32,1] < 2.49) * (2.64*.4819)
    y = boards[:,:,1]
    y[y < 2.49] = -.16
    for batten in boards[2::3]:
        for h in (.238,1.28,2.329):
            fixing(c.prim(5)['material'], (batten[:,0].mean(),h,batten[:,2].max()),f.Z,.0055)
    # Join the zinc sill and continue the cast foundation under it.
    sill = c.vertices(1).reshape(-1,48,3)[64:66,:,0]
    sill[0,sill[0] > 0] = sill[1].max()
    cut(1, np.arange(len(c.vertices(1)))//48 == 65)
    cast, seal = (c.prim(i)['material'] for i in (2,3))
    for x in (2.07125,2.95375):
        c.box(cast,(x,-.696,8.911),(.8775,1.044,.114),radius=.006)
        for a in (x-.31925,x+.31925):
            c.tube(seal,(a,-.332,8.965),(a,-.332,8.97),.017)
            c.tube(cast,(a,-.332,8.968),(a,-.332,8.9706),.013,.011)
    x,_,z = c.vertices(4).T
    flashing = (z > 8.8) & (x > 1.63) & (x < 1.64)
    assert flashing.any()
    x[flashing] += 1.748


def deck():
    assert f.doc['asset']['extras']['east_exit']
    # Retain the single fascia board flush with the front edge.
    cut(4, c.vertices(4)[:, 2] > -5.985)
    assert len(c.vertices(4)) == 48
    # Widen the west exit up to the end of the new bridge. Move the post
    # with its hardware and re-space the seven balusters in the last bay.
    timbers = c.vertices(3).reshape(-1, 48, 3)
    assert np.isclose(timbers[105,:,2].mean(), -4.685)
    timbers[105:110,:,2] -= .093
    beams = timbers[120:123,:,2]
    beams[beams > -5] -= .093
    for slat, z in zip(timbers[123:130], np.linspace(-4.836, -5.927, 9)[1:-1]):
        slat[:,2] += z - slat[:,2].mean()
    omit = np.zeros(len(timbers), dtype=bool)
    omit[100:105] = omit[110:120] = True
    cut(3, omit.repeat(48))
    for i in (8, 10):
        x,y,z = c.vertices(i).T
        rail = (x < -4.35) & (y > .05)
        z[rail & (abs(z+4.685) < .08)] -= .093
        cut(i, rail & (abs(z+3.385) < .08))
    for node in f.doc['scenes'][0]['nodes']:
        i = f.doc['nodes'][node]['mesh']
        tri = c.vertices(i)[c.data(c.prim(i)['indices']).reshape(-1,3)]
        assert tri[:,:,1].min() >= -.161
        assert not ((tri[:,:,0].min(1) < -4.34) & (tri[:,:,1].max(1) > .01)
                    & (tri[:,:,2].max(1) > -4.69999) & (tri[:,:,2].min(1) < -2.16301)).any()


def rooms():
    # The TV battens and shelf are now visible in profile from the armchair.
    timber = c.vertices(0).reshape(-1,216,3)
    for back in (timber[35:39,:,2],timber[39,:,2]):
        back[back > back.max()-.01] += 8.70-back.max()
    # cottage.interior batches the cornices, skirting and jambs in walnut.
    # The second set of jambs belongs to the old library partition.
    cut(0, np.isin(np.arange(len(c.vertices(0)))//216, [13,14,26,27,28,32,33,34]))
    cut(1, np.isin(np.arange(len(c.vertices(1)))//24, [12,13,15,16,18]))
    plaster = c.prim(1)['material']
    # Confine the lower ceiling to the actual bay and close its upper return.
    f.node = 'Reading bay'
    c.box(plaster,(4.95,3.09,7.35),(.9,.14,2.7))
    c.box(plaster,(4.6,3.4,7.38),(.2,.48,3.))
    # Seat the window head below the sloped roof and scribe both end caps to it.
    for i in (1,2):
        x,y,_ = c.vertices(i).T
        y[(x > 5.39) & (y > 3.6)] -= .41
    x,y,_ = c.vertices(2)[-432:].T
    top = y > 3.17
    y[top] += .053-(x[top]-5.31)*.103
    m = c.prim(0)['material']
    c.box(m,(4.9175,.07,6.013),(.965,.14,.026))
    c.box(m,(5.387,.07,7.35),(.026,.14,2.65))
    c.box(m,(2.061,.07,8.687),(6.678,.14,.026))
    if f.doc['asset']['extras'].get('rebated'):
        cut(15, c.vertices(15)[:,0] > 0)
        assert c.vertices(15)[:,0].max() < 0
    else:
        f.node = 'Door joinery'
        for x in (-2.547,-1.437):
            c.box(m,(x,1.182,5.118),(.019,2.364,.022),radius=.002)
        c.box(m,(-1.992,2.355,5.118),(1.091,.019,.022),radius=.002)
    for i in (0,1):
        x,y,_ = c.vertices(i).T
        assert not ((x > 3.2) & (x < 4.2) & (y > .15) & (y < 3.1)).any()


def track():
    m = c.prim(6)['material']
    c.box(m,(0,2.569,-1.906),(6.09,.046,.16),radius=.002)
    for s in (-1,1):
        c.box(m,(s*3.025,1.273,-1.904),(.056,2.546,.159),radius=.002)


if __name__ == '__main__':
    for build in (shell, roof, rooms, deck):
        path = 'house/'+build.__name__
        extras = c.raw(path)['asset'].setdefault('extras',{})
        marker = 'raised_deck' if build is deck else 'open_plan'
        if not extras.get(marker):
            f.node = 'Joinery'
            build()
            extras[marker] = True
            f.save(path)
