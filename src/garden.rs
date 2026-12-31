//! Metres in the GLB coordinate system (x east, z toward the porch).
//! garden.bin is baked alongside the nature modules. Each 50 mm sample holds signed
//! elevation in mm and two bits for paving and solid woodland, respectively.
use crate::walk::{BACK, DECK, HALF_WIDTH, RADIUS, WINDOWS};
use bevy::prelude::*;

const NX: usize = 481;
const NZ: usize = 701;
const GRID: &[u8; 3 * NX * NZ] = include_bytes!("../assets/garden.bin");
pub const DOOR: f32 = 2.46;
pub const WEST: f32 = -2.735;
const GAZEBO: Vec2 = Vec2::new(6.7, -13.42);

pub fn indoors(p: Vec2) -> bool {
    p.x.abs() < HALF_WIDTH && (WINDOWS..=BACK).contains(&p.y)
}

fn cell(p: Vec2) -> Vec2 {
    let z = p.y - 3.2 * ((p.y - 0.6) / 8.1).clamp(0., 1.);
    (Vec2::new(p.x, z) + Vec2::new(12., 23.)) * 20.
}
fn flags(p: Vec2) -> u8 {
    if terrace(gazebo(p)) {
        return 1;
    }
    let pos = cell(p).round();
    if pos.x < 0. || pos.y < 0. || pos.x >= NX as f32 || pos.y >= NZ as f32 {
        return 2;
    }
    GRID[3 * (NX * pos.y as usize + pos.x as usize) + 2]
}

pub fn soft_ground(p: Vec2) -> bool {
    !(p.x.abs() <= HALF_WIDTH && (DECK..=BACK).contains(&p.y)
        || west_stair(p)
        || porch(p)
        || shelter(p))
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
    Transform::from_xyz(GAZEBO.x, 0., GAZEBO.y).with_rotation(Quat::from_rotation_y(-0.56))
}
fn gazebo(p: Vec2) -> Vec2 {
    Mat2::from_angle(-0.56) * (p - GAZEBO)
}
fn terrace(q: Vec2) -> bool {
    (0.98..5.28).contains(&q.x) && (-1.59..2.89).contains(&q.y)
}
pub fn shelter(p: Vec2) -> bool {
    let q = gazebo(p).abs();
    q.x < 1.32 && q.y < 1.2
}

fn west_stair(p: Vec2) -> bool {
    (-5.49..=-4.1).contains(&p.x) && (p.y - WEST).abs() < 0.65
}
fn porch(p: Vec2) -> bool {
    (p.x - DOOR).abs() < 1.15 && (BACK..10.79).contains(&p.y)
}

// Feet move along the walking line over stair nosings instead of teleporting
// up each riser. Blend both flights into their own local landing.
pub fn level(p: Vec2) -> f32 {
    if p.x.abs() <= HALF_WIDTH && (DECK..=BACK).contains(&p.y) {
        return 0.;
    }
    if west_stair(p) {
        return soil(p) * ((-p.x - 4.50) / 0.99).clamp(0., 1.);
    }
    if porch(p) {
        return soil(p) * ((p.y - 9.726) / 1.064).clamp(0., 1.);
    }
    let q = gazebo(p);
    if q.x.abs() < 1.33 && q.y.abs() <= 1.56 {
        return soil(p).lerp(-0.132, ((1.56 - q.y) / 0.504).clamp(0., 1.));
    }
    // Ease onto the flagstone apron from the garden path.
    let edge = (Vec2::new(2.15, 2.24) - (q - Vec2::new(3.13, 0.65)).abs()).min_element();
    if edge > -0.38 {
        return soil(p).lerp(-0.396, ((edge + 0.38) / 0.38).min(1.));
    }
    soil(p)
}

// A 5 x 3 footprint spans heel to toe. The centre of each foot is
// offset from the line of travel. At an edge both layers sound in
// the same contact. Wood, the room and the gazebo stay silent.
pub fn grass_share(p: Vec2, forward: Vec2, left: bool) -> Option<u8> {
    let side = forward.perp();
    let foot = p + side * if left { -0.085 } else { 0.085 };
    if (foot.x.abs() <= HALF_WIDTH && (DECK..=BACK).contains(&foot.y))
        || west_stair(foot)
        || porch(foot)
        || shelter(foot)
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
    if (p.y - WEST).abs() < 0.335 && (-5.49..=-4.1).contains(&p.x) {
        return true;
    }
    if west_stair(p) {
        return false;
    }
    if at_door(p) {
        return true;
    }
    if dx < 0.68 && (9.19..10.79).contains(&p.y) {
        return true;
    }
    if p.x.abs() < 4.84 && p.y > DECK - RADIUS && p.y < BACK - 0.01 {
        return false;
    }
    if p.x.abs() < 5.135 && (-2.32..9.27).contains(&p.y) {
        return false;
    }
    if p.y > BACK && p.y < 10.05 && dx < 1.833 {
        return false;
    }
    if (10.05..10.79).contains(&p.y) && dx < 1.191 {
        return false;
    }
    if (5.04..5.72).contains(&p.x) && (1.01..5.79).contains(&p.y) {
        return false;
    }
    forest_clear(p)
}

// The ball shares the woodland boundary, but has its own finite deck rails.
pub fn object_clear(p: Vec2) -> bool {
    flags(p) & 2 == 0
}

pub fn forest_clear(p: Vec2) -> bool {
    if flags(p) & 2 != 0 {
        return false;
    }
    let q = gazebo(p);
    if (q.x - 3.17).abs() < 1.85 && (q.y + 0.708).abs() < 0.734 {
        return false;
    }
    let x = q.x.abs();
    // Open front, two benches, posts, table and timber back.
    let back = x < 1.53 && (q.y + 1.045).abs() < 0.344;
    let sides = (0.45..1.54).contains(&x) && (-1.37..1.36).contains(&q.y);
    let table = x < 0.845 && q.y.abs() < 0.669;
    !(back || sides || table)
}
