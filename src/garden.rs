//! Metres in the GLB coordinate system (x east, z toward the porch).
//! garden.bin is baked alongside the nature modules. Each 50 mm sample holds signed
//! elevation in mm and two bits for paving and solid woodland, respectively.
use crate::walk::{BACK, DECK, HALF_WIDTH, RADIUS, WINDOWS};
use bevy::prelude::*;

const NX: usize = 481;
const NZ: usize = 701;
const GRID: &[u8; 3 * NX * NZ] = include_bytes!("../assets/garden.bin");
pub const DOOR: f32 = 2.46;
#[cfg(test)]
pub const WEST: f32 = -2.735;
pub const BAY_EAST: f32 = 5.4;
const GAZEBO: Vec2 = Vec2::new(-14.19, -12.50);
const MID_LEVEL: f32 = -2.04;
const APRON_LEVEL: f32 = -4.52;
const LANDING: f32 = 10.79;
const STAIR_END: f32 = 11.93;

pub fn east_wall(z: f32) -> f32 {
    if z >= 6. { BAY_EAST } else { HALF_WIDTH }
}

// The whole footprint must fit, including at the inside corner of the reading nook.
pub fn on_floor(p: Vec2, half: Vec2) -> bool {
    p.x - half.x >= -HALF_WIDTH
        && p.x + half.x <= east_wall(p.y - half.y)
        && p.y - half.y >= DECK
        && p.y + half.y <= BACK
}

pub fn indoors(p: Vec2) -> bool {
    p.y >= WINDOWS && on_floor(p, Vec2::ZERO)
}

pub fn cookhouse(p: Vec2) -> bool {
    (-17.8..=-13.0).contains(&p.x) && (-7.95..=-3.05).contains(&p.y)
}

pub fn banya(p: Vec2) -> bool {
    (6.50..=11.80).contains(&p.x) && (-5.0..=-0.40).contains(&p.y)
}

pub fn bridge(p: Vec2) -> bool {
    ((HALF_WIDTH - RADIUS..=6.50).contains(&p.x) && (p.y + 3.85).abs() <= 0.90)
        || ((-6.70..=-HALF_WIDTH + RADIUS).contains(&p.x) && (-4.45..=-2.51).contains(&p.y))
}

// Follow the walking line over the two flights of twelve 17 cm risers.
// The landing doglegs around the lower flight to reach the cookhouse.
pub fn annex_level(p: Vec2) -> Option<f32> {
    if cookhouse(p) {
        return Some(MID_LEVEL);
    }
    if bridge(p) {
        return Some(0.);
    }
    if banya(p) {
        let tile = p.x > 9.63 && p.y <= -2.16;
        return Some(if tile { 0.019 } else { 0. });
    }
    if (-4.70..=-3.20).contains(&p.y) {
        if (-10.0..=-6.70).contains(&p.x) {
            return Some(MID_LEVEL * ((-6.70 - p.x) / 3.30));
        }
        if (-13.0..=-10.0).contains(&p.x) {
            return Some(MID_LEVEL);
        }
    }
    if (-13.0..=-11.50).contains(&p.x) && (-7.70..=-4.70).contains(&p.y) {
        return Some(MID_LEVEL);
    }
    if (-11.50..=-10.0).contains(&p.x) && (-8.0..=-4.70).contains(&p.y) {
        return Some(MID_LEVEL * (1. + (-4.70 - p.y) / 3.30));
    }
    None
}

fn cell(mut p: Vec2) -> Vec2 {
    // Invert the two local path deformations in cottage.py before the original stretch.
    if p.y > 9. {
        let shift = 1.05 * ((p.x + 4.) / 5.).min((5.6 - p.x) / 2.).clamp(0., 1.);
        p.y -= shift * ((p.y - 9.) / (1.6 + shift)).clamp(0., 1.);
    }
    let z = p.y - 3.2 * ((p.y - 0.6) / 8.1).clamp(0., 1.);
    (Vec2::new(p.x, z) + Vec2::new(12., 23.)) * 20.
}
pub const TRAILHEAD: f32 = -7.80;
fn flags(p: Vec2) -> u8 {
    if terrace(gazebo(p)) {
        return 1;
    }
    if p.y <= TRAILHEAD {
        return if crate::lake::clear(p) {
            u8::from(!crate::lake::soft_ground(p))
        } else {
            2
        };
    }
    let pos = cell(p).round();
    if pos.x < 0. || pos.y < 0. || pos.x >= NX as f32 || pos.y >= NZ as f32 {
        return 2;
    }
    GRID[3 * (NX * pos.y as usize + pos.x as usize) + 2]
}

pub fn soft_ground(p: Vec2) -> bool {
    !(on_floor(p, Vec2::ZERO) || porch(p) || shelter(p) || annex_level(p).is_some())
        && flags(p) & 1 == 0
}

fn soil(p: Vec2) -> f32 {
    let g = cell(p).clamp(Vec2::ZERO, Vec2::new((NX - 2) as f32, (NZ - 2) as f32));
    let start = g.x as usize + NX * g.y as usize;
    let h = |i: usize| {
        let a = 3 * (start + i);
        i16::from_le_bytes([GRID[a], GRID[a + 1]]) as f32 * 0.001
    };
    h(0).lerp(h(1), g.x.fract())
        .lerp(h(NX).lerp(h(NX + 1), g.x.fract()), g.y.fract())
}
pub fn pavilion() -> Transform {
    Transform::from_xyz(GAZEBO.x, APRON_LEVEL + 0.396, GAZEBO.y)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::PI))
}
fn gazebo(p: Vec2) -> Vec2 {
    GAZEBO - p
}
fn terrace(q: Vec2) -> bool {
    apron_edge(q) >= 0.
}
fn apron_edge(q: Vec2) -> f32 {
    (Vec2::new(3.24, 2.25) - (q - Vec2::new(2.05, 0.65)).abs()).min_element()
}
pub fn shelter(p: Vec2) -> bool {
    let q = gazebo(p).abs();
    q.x < 1.32 && q.y < 1.2
}

pub fn porch(p: Vec2) -> bool {
    (p.x - DOOR).abs() < if p.y < LANDING { 1.564 } else { 0.972 }
        && (BACK..STAIR_END).contains(&p.y)
}

// Feet move along the walking line over stair nosings instead of teleporting
// up each riser. Blend both flights into their own local landing.
pub fn level(p: Vec2) -> f32 {
    if on_floor(p, Vec2::ZERO) {
        return 0.;
    }
    if let Some(y) = annex_level(p) {
        return y;
    }
    if porch(p) {
        return soil(p) * ((p.y - LANDING) / (STAIR_END - LANDING)).clamp(0., 1.);
    }
    let q = gazebo(p);
    if q.x.abs() < 1.19 && q.y.abs() <= 1.56 {
        return APRON_LEVEL.lerp(APRON_LEVEL + 0.264, ((1.56 - q.y) / 0.504).clamp(0., 1.));
    }
    if terrace(q) {
        return APRON_LEVEL;
    }
    if p.y < 5.4 {
        return crate::lake::level(p);
    }
    soil(p)
}

// A 5 x 3 footprint spans heel to toe. The centre of each foot is
// offset from the line of travel. At an edge both layers sound in
// the same contact. Wood, the room and the gazebo stay silent.
pub fn grass_share(p: Vec2, forward: Vec2, left: bool) -> Option<u8> {
    let side = forward.perp();
    let foot = p + side * if left { -0.085 } else { 0.085 };
    if on_floor(foot, Vec2::ZERO)
        || annex_level(foot).is_some()
        || porch(foot)
        || shelter(foot)
        || crate::lake::pier(foot)
    {
        return None;
    }
    let mut grass = 0;
    for along in [-0.12, -0.06, 0., 0.06, 0.12] {
        for across in [-0.055, 0., 0.055] {
            if flags(foot + forward * along + side * across) & 1 == 0 {
                grass += 17; // 255 / 15
            }
        }
    }
    Some(grass)
}

pub fn at_door(p: Vec2) -> bool {
    (p.x - DOOR).abs() < 0.344 && (BACK - RADIUS..=9.21).contains(&p.y)
}

pub fn outside_clear(p: Vec2) -> bool {
    // Stair side cheeks, porch posts, open leaf and a shoe bench define
    // single continuous routes. No step from the ground through a railing.
    let dx = (p.x - DOOR).abs();
    if annex_level(p).is_some() {
        return true;
    }
    if p.y <= TRAILHEAD {
        return forest_clear(p);
    }
    if at_door(p) {
        return true;
    }
    if dx < 0.68 && (9.19..STAIR_END).contains(&p.y)
        || dx < 1.09 && (9.32..LANDING - RADIUS).contains(&p.y)
    {
        return true;
    }
    if (HALF_WIDTH..BAY_EAST + 0.59).contains(&p.x) && (5.5..9.33).contains(&p.y) {
        return false;
    }
    if p.x.abs() < 4.84 && p.y > DECK - RADIUS && p.y < BACK - 0.01 {
        return false;
    }
    if p.x.abs() < 5.135 && (-2.32..9.27).contains(&p.y) {
        return false;
    }
    if p.y > BACK && p.y < LANDING + 0.31 && dx < 1.833 {
        return false;
    }
    if (LANDING..STAIR_END).contains(&p.y) && dx < 1.191 {
        return false;
    }
    forest_clear(p)
}

// The ball shares the woodland boundary, but has its own finite deck rails.
pub fn object_clear(p: Vec2) -> bool {
    if (TRAILHEAD..5.40).contains(&p.y) {
        // A ball can clear the railing and land on the bank.
        return (-19.48..=11.8).contains(&p.x);
    }
    flags(p) & 2 == 0
}

pub fn forest_clear(p: Vec2) -> bool {
    let q = gazebo(p);
    if !terrace(q) {
        return (p.y >= 5.40 || p.y <= TRAILHEAD) && flags(p) & 2 == 0;
    }
    if (q.x - 3.17).abs() < 1.85 && (q.y + 0.708).abs() < 0.734
        || (q.x - 4.82).abs() < 0.61 && (q.y - 1.27).abs() < 1.48
    {
        return false;
    }
    let x = q.x.abs();
    // Open front, two benches, posts, table and timber back.
    let back = x < 1.53 && (q.y + 1.045).abs() < 0.344;
    let sides = (0.45..1.54).contains(&x) && (-1.37..1.36).contains(&q.y);
    let table = x < 0.845 && q.y.abs() < 0.669;
    !(back || sides || table)
}
