"""Bake two periodic cloud layers. Run with Python 3, numpy and Pillow."""
from pathlib import Path
import numpy as np
from PIL import Image

# Channels RG are low cumulus cover and light, BA are high wisps and light.
# Periodic noise avoids popping or fading as clouds cross a tile boundary.
size = 1024
rng = np.random.default_rng(9521)
y,x = np.mgrid[:size,:size]/size


def noise(width, height):
    values = rng.standard_normal((height,width))
    def weights(t, count):
        t = t*count
        i = t.astype(int)
        f = t-i
        return i, (i+1)%count, f*f*(3-2*f)
    a,b,u = weights(x,width)
    c,d,v = weights(y,height)
    return ((1-v)*((1-u)*values[c,a]+u*values[c,b])
            + v*((1-u)*values[d,a]+u*values[d,b]))


def field(w,h,falloff):
    return sum(noise(w<<i,h<<i)*falloff**i for i in range(6))


def ramp(v):
    v = np.clip(v,0,1)
    return v*v*(3-2*v)


def layer(low):
    # Cells with small cauliflower edges, and a second elongated, thinner sheet.
    base = field(9,11,.58) if low else field(5,14,.60)
    density = base + .17*field(33,31,.56)
    alpha = ramp((density-.08)/1.39) if low else .72*ramp((density-.04)/1.56)
    # Integrate towards the lit edge at several scales to shade the billows.
    occlusion = sum(ramp(np.roll(density, (i,-i), (0,1))*.62)
                    for i in (4,10,20,38,60)) / 5
    light = np.clip(.92 - .76*occlusion + .12*noise(17,19)
                    + .23*(density-np.roll(density, (6,-6), (0,1))), .08, 1)
    return alpha, light


if __name__ == "__main__":
    data = np.dstack((*layer(True),*layer(False)))
    # Duplicate the first row and column so bilinear filtering joins the edges
    # without crossing onto a neighbouring cubemap face.
    pixels = np.pad(np.rint(data*255).astype('uint8'),((0,1),(0,1),(0,0)),mode='wrap')
    Image.fromarray(pixels).save(Path(__file__).resolve().parents[1]/'assets/clouds.png')
