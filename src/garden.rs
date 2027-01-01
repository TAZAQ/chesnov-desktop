//! World 2.0. Raised floors take precedence over the terrain under the piles.
use crate::{
    ambience::Surface,
    lake,
    walk::{BACK, DECK, HALF_WIDTH, OPENING, WINDOWS},
};
use bevy::prelude::*;

const GRID: &[u8; 3 * 481 * 701] = include_bytes!("../assets/garden.bin");
pub const BAY: f32 = 5.4;
pub const KITCHEN: Vec2 = Vec2::new(-13., -5.5);
pub const BATH: Vec2 = Vec2::new(6.5, -3.72);
pub const SHOWER: Vec2 = Vec2::new(9.57, -3.87);
pub const STEAM: Vec2 = Vec2::new(8.4, -2.52);
pub const GAZEBO: Vec2 = Vec2::new(-14.19, -11.15);
const APRON: f32 = -4.52;
const BATH_FLOOR: Rect = Rect::new(6.5, -5., 11.8, -0.4);
const KITCHEN_FLOOR: Rect = Rect::new(-17.8, -7.95, -13., -3.05);

pub fn on_floor(p: Vec2, half: Vec2) -> bool {
    let right = if p.y - half.y >= 6. { BAY } else { HALF_WIDTH };
    p.x - half.x >= -HALF_WIDTH
        && p.x + half.x <= right
        && p.y - half.y >= DECK
        && p.y + half.y <= BACK
}

pub fn indoors(p: Vec2) -> bool {
    p.y >= WINDOWS && on_floor(p, Vec2::ZERO)
}

fn within(p: Vec2, x0: f32, x1: f32, z0: f32, z1: f32) -> bool {
    (x0..=x1).contains(&p.x) && (z0..=z1).contains(&p.y)
}

pub fn banya(p: Vec2) -> bool {
    BATH_FLOOR.contains(p)
}

pub fn cookhouse(p: Vec2) -> bool {
    KITCHEN_FLOOR.contains(p)
}

pub fn pavilion() -> Transform {
    Transform::from_xyz(GAZEBO.x, -4.28, GAZEBO.y)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
}

pub fn shelter(p: Vec2) -> bool {
    let q = (p - GAZEBO).abs();
    q.x <= 1.33 && q.y <= 1.33
}

fn ramp(p: Vec2) -> bool {
    (p.x - GAZEBO.x).abs() <= 0.75 && (-13.0..=-12.48).contains(&p.y)
}

fn landing(p: Vec2) -> bool {
    within(p, -13., -10., -6.35, -3.2) || within(p, -13., -11.5, -7.7, -6.35)
}

fn apron(p: Vec2) -> bool {
    within(p, -19.48, -13., -15.4, -10.9)
}

// Keep the centre line on the stair nosings without a camera jump at each riser.
fn floor(p: Vec2) -> Option<f32> {
    if on_floor(p, Vec2::ZERO)
        || within(p, 4.5, 6.5, -4.75, -2.95)
        || within(p, -6.7, -4.5, -4.88, -2.12)
    {
        return Some(0.);
    }
    if banya(p) {
        return Some(if p.x > SHOWER.x && p.y < -2.1 {
            0.019
        } else {
            0.
        });
    }
    if cookhouse(p) || landing(p) {
        return Some(-2.04);
    }
    if within(p, -10., -6.7, -4.7, -3.2) {
        return Some(2.04 * (p.x + 6.7) / 3.3);
    }
    if within(p, -11.5, -10., -9.65, -6.35) {
        return Some(-2.04 + 2.04 * (p.y + 6.35) / 3.3);
    }
    if shelter(p) || ramp(p) {
        return Some(APRON + 0.24 * ((p.y + 13.) / 0.52).min(1.));
    }
    apron(p).then_some(APRON)
}

// garden.bin follows the original non-uniform forest coordinates. Never
// extrapolate this grid across the beach or use woodland flags under decks.
fn forest(p: Vec2) -> (f32, bool) {
    let shift = 1.05 * ((p.x + 4.) / 5.).min((5.6 - p.x) / 2.).clamp(0., 1.);
    let z = p.y - shift * ((p.y - 9.) / (1.6 + shift)).clamp(0., 1.);
    let z = z - 3.2 * ((z - 0.6) / 8.1).clamp(0., 1.);
    let g = Vec2::new(p.x + 12., z + 23.) * 20.;
    let pt = g.clamp(Vec2::ZERO, Vec2::new(480., 700.));
    let i = (pt.x as usize).min(479);
    let j = (pt.y as usize).min(699);
    let h = |di: usize, dj: usize| {
        let k: usize = 3 * ((j + dj) * 481 + i + di);
        i16::from_le_bytes([GRID[k], GRID[k + 1]]) as f32 * 0.001
    };
    let dx = pt.x - i as f32;
    let height = h(0, 0)
        .lerp(h(1, 0), dx)
        .lerp(h(0, 1).lerp(h(1, 1), dx), pt.y - j as f32);
    let k = 3 * (481 * pt.y.round() as usize + pt.x.round() as usize);
    (height, pt == g && GRID[k + 2] & 2 == 0)
}

pub fn level(p: Vec2) -> f32 {
    floor(p).unwrap_or_else(|| {
        if p.y <= 5.4 {
            lake::level(p)
        } else {
            forest(p).0
        }
    })
}

pub fn surface(p: Vec2) -> Surface {
    if banya(p) && p.x > SHOWER.x && p.y < -2.1 {
        Surface::Tile
    } else if apron(p) && !shelter(p) && !ramp(p) {
        Surface::Stone
    } else if floor(p).is_some() || lake::pier(p) {
        Surface::Wood
    } else if lake::soft_ground(p) {
        Surface::Sand
    } else {
        Surface::Grass
    }
}

pub fn soft_ground(p: Vec2) -> bool {
    matches!(surface(p), Surface::Grass | Surface::Sand)
}

// Test the whole footprint at a junction, allowing it to straddle both
// rectangles. This route ends at the foot of the second flight.
pub(super) fn upper_clear(p: Vec2, r: f32) -> bool {
    if on_floor(p, Vec2::splat(r)) {
        return (p.y - WINDOWS).abs() > r + 0.055 || p.x.abs() < OPENING - r;
    }
    if within(p, 4.5 - r, 6.5 + r, -4.75 + r, -2.95 - r) {
        return p.x < 6.5 - r - 0.07 || (p.y - BATH.y).abs() < 0.62 - r;
    }
    if BATH_FLOOR.inflate(-r).contains(p) {
        return true;
    }
    if within(p, -6.7 + r, -4.5 + r, -4.88 + r, -2.12 - r)
        || within(p, -10. - r, -6.7 + r, -4.7 + r, -3.2 - r)
    {
        return true;
    }
    KITCHEN_FLOOR.inflate(-r).contains(p)
        || within(
            p,
            -13. - r,
            -13. + r,
            KITCHEN.y - 0.62 + r,
            KITCHEN.y + 0.62 - r,
        )
        || within(p, -13. + r, -10. - r, -6.35 + r, -3.2 - r)
        || within(p, -13. + r, -11.5 - r, -7.7 + r, -6.35 + r)
        || within(p, -11.5 + r, -10. - r, -9.65, -6.35 + r)
}

pub fn clear(p: Vec2, r: f32) -> bool {
    if upper_clear(p, r) {
        return true;
    }
    if (p.x - GAZEBO.x).abs() <= 1.33 - r && (-12.48 + r..=-9.82 - r).contains(&p.y)
        || (p.x - GAZEBO.x).abs() <= 0.75 - r && (-13.0..=-12.48 + r).contains(&p.y)
    {
        return true;
    }
    if within(p, -19.48 + r, -13., -15.4, -10.9 - r) {
        // Enter the raised gazebo only from the sloping front.
        return (p.x - GAZEBO.x).abs() >= 1.33 + r || p.y <= -13.;
    }
    // The grass beside the stairs is lower than the treads. Only the
    // last riser connects the two routes, even beside the kitchen landing.
    if p.y > -9.65 && (-11.5 - r..=-10. + r).contains(&p.x) {
        return false;
    }
    lake::clear(p)
}

// A railing can be cleared by a throw. The two exterior walls enclose
// their floors on all four sides, with a single opening to the decking.
pub fn object_clear(p: Vec2, r: f32) -> bool {
    for (bounds, door) in [(BATH_FLOOR, BATH), (KITCHEN_FLOOR, KITCHEN)] {
        if bounds.inflate(r).contains(p) {
            let inset = r + 0.14;
            return bounds.inflate(-inset).contains(p)
                || ((p.x - door.x).abs() <= inset && (p.y - door.y).abs() <= 0.62 - r);
        }
    }
    if p.y >= WINDOWS - r - 0.035 {
        return clear(p, r);
    }
    floor(p).is_some() || lake::clear(p) || (p.y > -7.8 && forest(p).1)
}

// World-space heights, including the lintels above the three entrances.
pub fn ceiling(p: Vec2, r: f32) -> f32 {
    let at = |door: Vec2| (p.x - door.x).abs() <= 0.14 + r && (p.y - door.y).abs() <= 0.62;
    if at(KITCHEN) {
        -2.04 + 2.26
    } else if at(BATH) {
        2.27
    } else if (p.y - WINDOWS).abs() < r + 0.18 && p.x.abs() < OPENING {
        2.54
    } else if cookhouse(p) {
        -2.04 + 2.85
    } else if banya(p) {
        2.62
    } else if indoors(p) {
        3.46
    } else {
        f32::INFINITY
    }
}

#[test]
fn floors_override_the_ground_below_the_piles() {
    for (x, z, expected) in [
        (0., -5., 0.),
        (5.5, -3.9, 0.),
        (10.4, -3.2, 0.019),
        (-6.7, -3.95, 0.),
        (-8.35, -3.95, -1.02),
        (-10., -3.95, -2.04),
        (-15., -5.5, -2.04),
        (-10.75, -6.35, -2.04),
        (-10.75, -8., -3.06),
        (-10.75, -9.65, -4.08),
        (-16., -14., APRON),
        (-2.5, -23.9, -5.1),
    ] {
        assert!(
            (level(Vec2::new(x, z)) - expected).abs() < 0.001,
            "at {x}, {z}"
        );
    }
}

#[test]
fn beach_reaches_the_grass_but_not_the_terrace_or_low_branches() {
    let mut walk = crate::walk::Walk {
        position: Vec2::new(0., -10.5),
        ..default()
    };
    for (x, z) in [
        (-9.7, -8.1),
        (-9., -7.),
        (-6.7, -6.35),
        (0., -6.35),
        (8.4, -6.35),
        (8.5, -8.),
        (9.1, -11.7),
        (8.86, -13.2),
    ] {
        let p = Vec2::new(x, z);
        assert!(walk.room.clear(p), "grass blocked at {p}");
        assert_eq!(surface(p), Surface::Grass);
        assert_eq!(level(p), lake::ground(p));
    }
    for (x, z) in [
        (-9.5, -7.),
        (0., -6.3),
        (8.84, -8.),
        (9., -10.),
        (9.15, -11.7),
        (8.95, -13.5),
    ] {
        assert!(!walk.room.clear(Vec2::new(x, z)), "escaped at {x}, {z}");
    }
    walk.walk(Vec2::Y, 3.);
    assert!((-6.48..=-6.35).contains(&walk.position.y));
    assert_eq!(walk.footfall.surface, Surface::Grass);
    walk.walk(Vec2::NEG_Y, 3.);
    assert_eq!(walk.footfall.surface, Surface::Sand);
}

#[test]
fn grass_joins_the_lower_flight_only_at_its_foot() {
    let r = crate::walk::RADIUS;
    for i in 0..65 {
        let z = -6.4 - i as f32 * 0.05;
        assert!(upper_clear(Vec2::new(-10.75, z), r));
        for x in [-11.5, -10.] {
            assert!(!clear(Vec2::new(x, z), r), "open stair side at {x}, {z}");
        }
    }
    for x in [-11.5 + r, -10.75, -10. - r, -9.7] {
        let foot = Vec2::new(x, -9.65);
        assert!(clear(foot, r));
        assert!((level(foot) - level(foot - Vec2::Y * 0.02)).abs() < 0.02);
    }
}
