//! Continuation of the garden beyond the old windthrow, in world metres.
//! scripts/lake.py bakes the terrain, walking boundary and surface together.
use bevy::prelude::*;

pub const WATER_Y: f32 = -5.4;
const NX: usize = 241;
const NZ: usize = 309;
const GRID: &[u8; 3 * NX * NZ] = include_bytes!("../assets/lake.bin");

// Sampled every 10 cm eastward and downhill (-Z). The pier is flat above the shore.
fn cell(p: Vec2) -> Vec2 {
    Vec2::new(10. + p.x, -p.y - 20.4) * 10.
}

fn surface(p: Vec2) -> u8 {
    let q = cell(p).round();
    if q.x < 0. || q.x >= NX as f32 || q.y < 0. || q.y >= NZ as f32 {
        return 0;
    }
    GRID[(q.y as usize * NX + q.x as usize) * 3 + 2]
}

fn pier_offset(p: Vec2) -> Vec2 {
    (p - Vec2::new(2.65, -52.1)).abs() - Vec2::new(0.78, 3.5)
}

pub fn pier(p: Vec2) -> bool {
    pier_offset(p).max_element() <= 0.
}

pub fn clear(p: Vec2) -> bool {
    surface(p) != 0 || ((p.x - 2.65).abs() <= 0.64 && (-55.47..=-48.6).contains(&p.y))
}

pub fn soft_ground(p: Vec2) -> bool {
    surface(p) == 1 && !pier(p)
}

pub fn level(p: Vec2) -> f32 {
    let g = cell(p).clamp(Vec2::ZERO, Vec2::new((NX - 1) as f32, (NZ - 1) as f32));
    let x = (g.x as usize).min(NX - 2);
    let z = (g.y as usize).min(NZ - 2);
    let h = |i: usize| {
        let k = (z * NX + x + i) * 3;
        i16::from_le_bytes([GRID[k], GRID[k + 1]]) as f32 * 0.001
    };
    let t = g.x - x as f32;
    let sand = h(0)
        .lerp(h(1), t)
        .lerp(h(NX).lerp(h(NX + 1), t), g.y - z as f32);
    // Let a stride bridge the lip at the foot of the pier, also from the sides.
    let t = (1. - pier_offset(p).max(Vec2::ZERO).length() / 0.38).max(0.);
    sand.lerp(WATER_Y + 0.30, t * t * (3. - 2. * t))
}

// Shared by the bake and the end-to-end walking test. Last two points are on the pier.
#[cfg(test)]
pub const ROUTE: &[Vec2] = &[
    Vec2::new(-3.36, -20.4),
    Vec2::new(-3.84, -21.05),
    Vec2::new(-4.11, -21.78),
    Vec2::new(-4.48, -22.66),
    Vec2::new(-5.18, -24.1),
    Vec2::new(-5.3, -25.1),
    Vec2::new(-4.92, -26.14),
    Vec2::new(-3.94, -27.13),
    Vec2::new(1.86, -29.94),
    Vec2::new(2.94, -30.97),
    Vec2::new(3.21, -32.0),
    Vec2::new(2.88, -33.08),
    Vec2::new(1.98, -34.04),
    Vec2::new(-2.87, -36.97),
    Vec2::new(-3.8, -38.03),
    Vec2::new(-4.02, -39.13),
    Vec2::new(-3.66, -40.27),
    Vec2::new(-2.67, -41.3),
    Vec2::new(1.11, -44.41),
    Vec2::new(2.51, -46.23),
    Vec2::new(2.65, -47.7),
    Vec2::new(2.65, -49.),
    Vec2::new(2.65, -55.32),
];

#[test]
fn beach_opens_across_the_last_turn() {
    // Take both short cuts straight over what used to be the ridge, then
    // walk the full strand sideways without stepping into deep water.
    let pier = Vec2::new(2.65, -48.);
    for (a, b) in [
        (Vec2::new(-3.66, -40.27), Vec2::new(-3.4, -47.)),
        (Vec2::new(-2.67, -41.3), pier),
        (Vec2::new(-2.6, -41.8), Vec2::new(3.2, -41.8)),
        (Vec2::new(-6.4, -47.), Vec2::new(11.9, -47.)),
    ] {
        let mut last = level(a);
        for i in 0..=1000 {
            let p = a.lerp(b, i as f32 * 0.001);
            assert!(clear(p) && crate::garden::outside_clear(p), "wall at {p}");
            assert!((level(p) - last).abs() < 0.025, "ridge at {p}");
            last = level(p);
        }
    }
    assert!(soft_ground(pier));
    for p in &ROUTE[4..18] {
        assert!(!soft_ground(*p), "paving lost at {p}");
    }
}

#[test]
fn continuous_path_ends_above_water() {
    for pair in ROUTE.windows(2) {
        let mut last = level(pair[0]);
        for i in 0..=100 {
            let p = pair[0].lerp(pair[1], i as f32 / 100.);
            assert!(clear(p), "blocked at {p}");
            assert!((level(p) - last).abs() < 0.04, "step at {p}");
            last = level(p);
        }
    }
    assert!(soft_ground(Vec2::new(2.65, -47.7)));
    assert!(pier(Vec2::new(2.65, -52.)));
    assert!(!clear(Vec2::new(1., -52.)));
    assert!(!clear(Vec2::new(2.65, -55.7)));
    for z in 0..60 {
        for x in 0..130 {
            let p = Vec2::new(1.35, -48.1) + Vec2::new(x as f32, -(z as f32)) * 0.02;
            for step in [Vec2::X, Vec2::Y] {
                let q = p + step * 0.02;
                if clear(p) && clear(q) {
                    assert!((level(p) - level(q)).abs() < 0.04, "step at {p}");
                }
            }
        }
    }
}
