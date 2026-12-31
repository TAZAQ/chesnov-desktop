"""After library.py, fit the doors and clear the old stair and skirt for the lakeside trestles."""
import numpy as np
import cottage as c
from cottage import f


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


def entrance():
    # Both flights share one timber mesh. Their screws share another.
    for i in (0, 7):
        cut(i, c.vertices(i)[:, 0] < 0)
        assert c.vertices(i)[:, 2].min() > 0


def shell():
    # The house and porch plinths stay. All six short piers are superseded.
    cut(12, c.vertices(12)[:, 2] < -2.15)
    assert np.isclose(c.vertices(12)[:, 2].min(), -2.11)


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


def door():
    # This imported door stores vertices in the original porch coordinates.
    # Rehang its three barrels on the outward face and keep the latch side.
    brass = c.vertices(1)
    brass[brass[:, 2] > 5.2, 0] -= .116
    for i in (0, 1):
        v = c.vertices(i)
        v[:, 2] = 4.79+(v[:, 2]-4.79)*(1.28/1.293)
        c.bounds(i)


def entry_rebate():
    m = c.prim(1)['material']
    c.box(m,(3.137,1.18,9.035-3.20),(.054,2.36,.091),radius=.002)
    c.box(m,(2.46,2.355,9.021-3.20),(1.30,.014,.12),radius=.002)
    c.box(m,(2.46,2.341,8.88-3.20),(1.22,.044,.025),radius=.002)


def room_rebates():
    m = c.prim(0)['material']
    for x in (-2.547,-1.437):
        c.box(m,(x,1.182,5.118),(.019,2.364,.022),radius=.002)
    c.box(m,(-1.992,2.355,5.118),(1.091,.019,.022),radius=.002)
    for z in (6.533,7.447):
        c.box(m,(3.293,1.182,z),(.022,2.364,.019),radius=.002)
    c.box(m,(3.293,2.355,6.99),(.022,.019,.895),radius=.002)


def track():
    m = c.prim(6)['material']
    c.box(m,(0,2.569,-1.906),(6.09,.046,.16),radius=.002)
    for s in (-1,1):
        c.box(m,(s*3.025,1.273,-1.904),(.056,2.546,.159),radius=.002)


def fit_doors():
    for name,build in [('door',door), ('entrance',entry_rebate),
                       ('rooms',room_rebates), ('shell',track)]:
        path = 'house/'+name
        extras = c.raw(path)['asset'].setdefault('extras',{})
        if not extras.get('rebated'):
            f.node = 'Door joinery'
            build()
            extras['rebated'] = True
            f.save(path)


if __name__ == '__main__':
    for build in (entrance, shell, deck):
        path = 'house/'+build.__name__
        extras = c.raw(path)['asset']['extras']
        if not extras.get('raised_deck'):
            build()
            extras['raised_deck'] = True
            f.save(path)
    fit_doors()
