"""Join the two guest buildings to the existing walkways. Run after lodges.py."""
from math import atan2, hypot
import numpy as np
import cottage as c
from cottage import box, line, tube, mat
import exterior_detail as exterior
import interior_detail as d
from lodges import block
from shore_grade import height as ground_height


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


# Landing heights are the tops of the boards. X and Z follow the scene axes.
RISE, GOING, STEPS = .17, .30, 12
MID = -STEPS*RISE
LOW = 2*MID


def crossings():
    c.begin()
    weathered = [larch('Landing plank '+str(i), tone) for i,tone in enumerate(
        [(.46,.547,.635),(.41,.498,.625),(.50,.595,.69)])]
    timber = larch("Oiled larch", (.75,.79,.85))
    dark = larch("Smoked larch", (.395,.426,.478))
    metal = c.black()
    iron = mat("Galvanized straps", "534f47", .68, .49)
    warm = mat("Lantern diffuser", "ffe3b2", emit=[1.,.57,.23])

    def beam(m, a, b, depth, width, radius=.004):
        # A local X axis follows the timber so the grain follows sloping cuts.
        dx,dy,dz = (j-i for i,j in zip(a,b))
        center = tuple((i+j)*.5 for i,j in zip(a,b))
        length = hypot(dx,dz)
        rot = c.rotation(yaw=atan2(-dz,dx),roll=atan2(dy,length))
        d.box(m, center, (hypot(length,dy),depth,width),rot,radius,1)

    def pile(x,z,head,size):
        half = size*.5
        # Sample all four corners, including the downhill side of each post.
        grade = ground_height(x+np.array([-half,-half,half,half]),z+np.array([-half,half,-half,half]))
        bottom = min(float(grade.min())-.38,head-.28)
        block(dark,(x,(bottom+head)/2,z),(size,head-bottom,size))
        if head+.09 > grade.min():
            block(iron,(x,head-.024,z),(size+.012,.151,size+.014))
            for side in (-1,1):
                block(metal,(x,head-.044,z+side*(half+.011)),(.045,.044,.014))
        return head-grade.max()

    def supports(xs, zs, seat, knee, size=.205):
        # Cap beams span the rows of piles, with a steel saddle at each joint.
        # Short knee braces leave the ground between piles clear on the slope.
        h = seat-.219
        for j,z in enumerate(zs):
            beam(dark,(xs[0]-.125,seat-.11,z),(xs[-1]+.125,seat-.11,z),.22,size)
            for i,x in enumerate(xs):
                opening = pile(x,z,h,size)
                for side in (-1,1):
                    if opening > .36 and 0 <= i+side < len(xs):
                        offset = min(knee,opening-.06,abs(xs[i+side]-x)*.44)
                        beam(timber,(x+side*.06,h-offset,z),(x+side*offset,h+.06,z),.13,.14)
                if j == 0 and opening > .46 and len(zs)>1:
                    length = min(knee,opening-.09,(zs[1]-zs[0])*.48)
                    beam(timber,(x,h-length,z+.05),(x,h+.06,z+length),.132,.14)
        for x in xs:
            if len(zs) < 2:
                continue
            # Flush cross headers carry the joists where the decking turns.
            beam(dark,(x,seat-.096,zs[0]),(x,seat-.096,zs[-1]),.194,.144)

    def plank(x,y,z,length,depth,n,across_x):
        size = (length,.044,depth) if across_x else (depth,.044,length)
        material = weathered[(n*7+n//4)%len(weathered)]
        d.box(material,(x,y-.022,z),size,np.eye(3),.0035,1)
        # Recessed fasteners at each end of the board.
        for s in (-1,1):
            step = s*(length/2-.117)
            for offset in (-.035,.035):
                px,pz = (x+step,z+offset) if across_x else (x+offset,z+step)
                c.quad(iron,*[(px+a,y+.0004,pz+b) for a,b in
                              ((-.005,.005),(.005,.005),(.005,-.005),(-.005,-.005))])

    def platform(x0,x1,z0,z1,y):
        # Short boards cross the joists. Multiple platforms may share a seam.
        across_x = x1-x0 <= z1-z0
        length,run = sorted((x1-x0,z1-z0))
        n = round(run/.15)
        dx,dz = (x0+x1)/2,(z0+z1)/2
        for i in range(n):
            pos = ((i+.5)/n-.5)*run
            x,z = (dx,dz+pos) if across_x else (dx+pos,dz)
            plank(x,y,z,length,run/n-.005,i,across_x)
        for t in np.linspace(.117,length-.117,1+round(length/.48)):
            if across_x:
                block(dark,(x0+t,y-.129,dz),(.094,.17,run))
            else:
                block(dark,(dx,y-.129,z0+t),(run,.17,.094))
        for x in (x0+.018,x1-.018):
            block(timber,(x,y-.134,dz),(.034,.178,z1-z0-.003))
        for z in (z0+.018,z1-.018):
            block(timber,(dx,y-.134,z),(x1-x0-.071,.178,.034))

    def post(x,z,y,lamp=False):
        block(dark,(x,y+.408,z),(.10,1.176,.10))
        block(iron,(x,y+.052,z),(.112,.107,.112))
        block(metal,(x,y+1.007,z),(.132,.024,.132))
        if lamp:
            block(warm,(x,y+1.10,z),(.104,.164,.104))
            for s in (-1,1):
                for t in (-1,1):
                    block(metal,(x+s*.051,y+1.10,z+t*.051),(.009,.17,.009))
            block(metal,(x,y+1.19,z),(.139,.021,.139))
            block(iron,(x,y+1.204,z),(.108,.011,.108))

    def rail(a,b):
        x,y,z = a
        dx,dy,dz = (j-i for i,j in zip(a,b))
        for h,depth,width in [(.931,.067,.083),(.144,.055,.061)]:
            beam(timber,(x,y+h,z),(x+dx,y+dy+h,z+dz),depth,width,.009)
        n = max(1,round(hypot(dx,dz)/.123))
        for i in range(1,n):
            t = i/n
            block(metal,(x+t*dx,y+t*dy+.536,z+t*dz),(.02,.762,.02))

    def flight(x,z,y,along_x):
        def at(t,offset=0):
            return (x-t,z+offset) if along_x else (x+offset,z-t)
        # The landing is the twelfth step. Two larch boards make a tread.
        for i in range(STEPS):
            level = y-RISE*i
            xx,zz = at(i*GOING-.016)
            block(dark,(xx,level-.115,zz),
                  (.032,.151,1.466) if along_x else (1.466,.151,.032))
            if i == STEPS-1:
                break
            for j in (0,1):
                xx,zz = at((i+(j+.5)/2)*GOING)
                plank(xx,level-RISE,zz,1.50,GOING/2-.004,i*2+j,not along_x)
        for off in (-.633,0,.633):
            x0,z0 = at(-.021,off)
            x1,z1 = at(3.321,off)
            beam(dark,(x0,y-.308,z0),(x1,y+MID-.156,z1),.213,.103)
        for off in (-.717,.717):
            # Housed strings conceal the end grain and close the gaps beneath the guards.
            x0,z0 = at(0,off)
            x1,z1 = at(3.30,off)
            beam(dark,(x0,y-.106,z0),(x1,y+MID-.09,z1),.333,.058)
        # One transverse bearer under all three stringers at the midspan.
        h = y+MID/2-.349
        x0,z0 = at(1.65,-.703)
        x1,z1 = at(1.65,.703)
        beam(dark,(x0,h-.096,z0),(x1,h-.096,z1),.194,.152)
        for off in (-.58,.58):
            pile(*at(1.65,off),h-.191,.155)

    # Terrace and high side of the bathhouse. No floating plinth on the lake side.
    supports(np.linspace(-4.29,4.29,6),[-5.74,-4.06,-2.36],-.16,.78,.245)
    supports([6.76,7.88,9.15,10.43,11.54],[-4.81,-2.70,-.65],-.807,.57,.225)

    supports([-17.52,-16.08,-14.68,-13.28],[-7.75,-6.12],MID-.66,.46,.206)

    platform(4.5,6.50,-4.75,-2.95,0)
    supports([4.75,6.25],[-4.59,-3.11],-.214,.57)
    # Keep the south newel and cap just clear of the fully opened sauna handle.
    for z,anchor,x in [(-4.705,-4.828,5.52),(-2.975,-2.872,5.31)]:
        post(x,z,0,z < -4)
        post(6.40,z,0)
        rail((4.431,0,anchor),(x,0,z))
        rail((x,0,z),(6.40,0,z))

    # West landing ends at the porch newel just outside the living room.
    platform(-6.70,-4.50,-4.85,-2.16,0)
    supports([-6.52,-4.69],[-4.67,-3.50,-2.34],-.214,.53)
    for z in (-4.778,-3.25,-2.21):
        post(-6.65,z,0,z != -3.25)
    rail((-6.65,0,-4.778),(-4.48,0,-4.778))
    rail((-6.65,0,-3.25),(-6.65,0,-2.21))
    rail((-6.65,0,-2.21),(-4.48,0,-2.21))
    # Offset brackets tie the straight southern rail into the porch post.
    for y in (.144,.931):
        block(iron,(-4.48,y,-2.172),(.073,.076,.122))

    # A full-width landing opposite the kitchen. The lower run starts
    # beyond the entire doorway, leaving a clear line across both flights.
    platform(-13,-10,-6.35,-3.2,MID)
    platform(-13,-11.5,-7.7,-6.35,MID)
    supports([-12.83,-11.67,-10.17],[-6.18,-4.76,-3.37],MID-.214,.45)
    supports([-12.83,-11.67],[-7.53,-6.52],MID-.214,.48)
    flight(-6.7,-3.95,0,True)
    flight(-10.75,-6.35,MID,False)
    for x,z in [(-12.95,-3.25),(-11.55,-3.25),(-10.05,-3.25),(-10.05,-4.65),
                (-12.95,-7.65),(-11.55,-7.65),(-11.55,-6.30),(-10.05,-6.30)]:
        post(x,z,MID,(x,z) in [(-10.05,-6.30),(-11.55,-7.65)])
    rail((-12.95,MID,-3.25),(-11.55,MID,-3.25))
    rail((-11.55,MID,-3.25),(-10.05,MID,-3.25))
    rail((-12.95,MID,-7.65),(-11.55,MID,-7.65))
    rail((-11.55,MID,-7.65),(-11.55,MID,-6.30))
    rail((-10.05,MID,-4.65),(-10.05,MID,-6.30))

    for z in (-4.65,-3.25):
        post(-8.35,z,MID/2)
        rail((-6.65,0,-4.778 if z < -4 else z),(-8.35,MID/2,z))
        rail((-8.35,MID/2,z),(-10.05,MID,z))
    for x in (-11.45,-10.05):
        post(x,-8.00,MID*1.5)
        post(x,-9.65,LOW,x > -11)
        rail((-11.55 if x < -11 else x,MID,-6.30),(x,MID*1.5,-8.00))
        rail((x,MID*1.5,-8.00),(x,LOW,-9.65))
    c.finish("house/crossings")


if __name__ == "__main__":
    crossings()
    door("lodge-door", 1.17, 2.24, True)
    door("wash-door", .94, 2.09, False)
    door("steam-door", .94, 2.09, True)
