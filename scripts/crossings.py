"""Join the two guest buildings to the existing walkways. Run after lodges.py."""
from math import atan2, hypot
import cottage as c
from cottage import box, line, tube, mat
import exterior_detail as exterior


def larch(name, rgb):
    timber = mat(name, "ffffff")
    exterior.pbr(timber, "larch", rgb)
    return timber


def door(name, width, height, glazed):
    """Local +Z is the hinge edge, as in the main house."""
    c.begin()
    frame = larch("Fumed larch", (.49, .55, .61))
    stock = larch("Quarter sawn", (1.14, 1.29, 1.44))
    metal, brass = c.black(), c.trim()
    edge = width / 2
    for side in (-1, 1):
        box(frame, (0, height/2, side*(edge-.057)), (.056, height, .114))
    for start, end in [(0, .15), (height-.116, height)]:
        box(frame, (0, (start+end)/2, 0), (.055, end-start, width-.226))
    sill = .74 if glazed else height-.116
    if glazed:
        # A slender light above a panelled kickboard. Smoked glass in the sauna.
        pane = c.glass() if height > 2.2 else mat("Bronze sauna glass", "754d32", rough=.14, alpha=.34)
        box(pane, (0, (height-.116+sill)/2, 0), (.008, height-.116-sill, width-.226))
        box(frame, (0, sill-.043, 0), (.053, .086, width-.226))
        for side in (-1, 1):
            box(stock, (0, (height-.116+sill)/2, side*(edge-.125)), (.033, height-.116-sill, .022))
        sill -= .086
    pitch = (width-.228)/8
    for i in range(8):
        box(stock, (0, (.15+sill)/2, (i-3.5)*pitch), (.041, sill-.15, pitch-.0016), radius=.002)
    for s in (-1, 1):
        z = .064-edge
        grip = stock if name == "steam-door" else brass
        for y in (.91, 1.24):
            tube(metal, (s*.026, y, z), (s*.092, y, z), .016)
        line(grip, .019, (s*.092, .855, z), (s*.092, 1.295, z))
        box(metal, (s*.028, .33, edge-.036), (.006, .112, .062))
    for y in (.28, 1.04, height-.39):
        tube(brass, (0, y, edge), (0, y+.1, edge), .014)
    c.finish("house/"+name)


def crossings():
    c.begin()
    timber = larch("Oiled larch", (.93, 1.04, 1.18))
    dark = larch("Smoked larch", (.49, .53, .58))
    metal = c.black()
    warm = mat("Amber opal", "ffe3b2", emit=[1., .57, .23])

    def boards(start, end, z, width, y, n):
        step = (end-start)/n
        for i in range(n):
            x = start+step*(i+.5)
            box(timber, (x, y-.024, z), (step-.004, .048, width), radius=.003)
            for s in (-1, 1):
                for dx in (-.033, .033):
                    exterior.fixing(metal, (x+dx, y, z+s*(width/2-.117)), c.Y, .004)
        for offset in (-1, 0, 1):
            box(dark, ((start+end)/2, y-.132, z+offset*(width/2-.117)),
                (end-start, .17, .108))

    def post(x, z, floor, lamp=False):
        box(dark, (x, (floor+.28)/2, z), (.10, floor+1.6, .10))
        box(metal, (x, floor+.94, z), (.12, .028, .12))
        if lamp:
            box(warm, (x, floor+1.024, z), (.094, .145, .094))
            box(metal, (x, floor+1.10, z), (.127, .02, .127))
            for a in (-.047, .047):
                for b in (-.047, .047):
                    box(metal, (x+a, floor+1.02, z+b), (.008, .14, .008))

    def rail(z, x0, x1, y0, y1, n):
        dx, dy = x1-x0, y1-y0
        for h, d in [(.89, .089), (.18, .056)]:
            box(timber, ((x0+x1)/2, h+(y0+y1)/2, z), (hypot(dx, dy), .055, d),
                roll=atan2(dy, dx), radius=.005)
        for i in range(1, n):
            box(metal, (x0+i*dx/n, .536+y0+i*dy/n, z), (.021, .683, .021))

    boards(4.50, 6.46, -3.85, 1.80, 0., 14)
    boards(-5.32, -4.25, -11.48, 1.94, -.12, 8)
    for i in range(3):
        x, y = -4.25+i*.283, -.22-.10*i
        boards(x, x+.283, -11.48, 1.94, y, 2)
        box(dark, (x+.26, y-.092, -11.48), (.03, .097, 1.914))
    for side in (-1, 1):
        z = -3.85+.855*side
        post(5.52, z, 0., side == -1)
        post(6.31, z, 0.)
        rail(z, 4.50, 5.52, 0., 0., 8)
        rail(z, 5.52, 6.31, 0., 0., 6)
        z = -11.48+.902*side
        post(-4.31, z, -.12, side == 1)
        post(-3.48, z, -.42)
        rail(z, -5.31, -4.31, -.12, -.12, 8)
        rail(z, -4.31, -3.48, -.12, -.42, 6)
    c.finish("house/crossings")


if __name__ == "__main__":
    crossings()
    door("lodge-door", 1.17, 2.24, True)
    door("wash-door", .94, 2.09, False)
    door("steam-door", .94, 2.09, True)
