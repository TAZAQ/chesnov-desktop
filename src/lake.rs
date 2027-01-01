//! Beach and lake bed. The sample grid points towards -Z, unlike site.npz.
use bevy::prelude::*;

pub const WATER_Y: f32 = -5.4;
const NX: usize = 361;
const NZ: usize = 275;
const GRID: &[u8; 3 * NX * NZ] = include_bytes!("../assets/lake.bin");
const PIER: Vec2 = Vec2::new(-2.5, -17.23 - 3.5);
const HALF: Vec2 = Vec2::new(0.78, 3.5);

// Sampled every 10 cm eastward and downhill (-Z). The pier is flat above the shore.
fn cell(p: Vec2) -> Vec2 {
    Vec2::new(p.x + 20., 5.4 - p.y) * 10.
}

fn surface(p: Vec2) -> u8 {
    let q = cell(p).round();
    if q.x < 0. || q.x >= NX as f32 || q.y < 0. || q.y >= NZ as f32 {
        return 0;
    }
    GRID[(q.y as usize * NX + q.x as usize) * 3 + 2]
}

fn pier_offset(p: Vec2) -> Vec2 {
    (p - PIER).abs() - HALF
}

pub fn pier(p: Vec2) -> bool {
    pier_offset(p).max_element() <= 1e-5
}

// The inland walking limit runs through the grass above the sand. The
// survey stores ground heights here too, but its surface flag marks sand only.
fn beach_grass(p: Vec2) -> bool {
    if !(-9.85..=9.1).contains(&p.x) || !(-13.5..=-6.35).contains(&p.y) {
        return false;
    }
    // Quarter ellipse from the terrace towards the stair rail.
    if p.x < -7. && p.y > -8. {
        let corner = (p - Vec2::new(-7., -8.)) / Vec2::new(2.85, 1.65);
        return corner.length_squared() <= 1.;
    }
    if p.x > 8.4 {
        // Round both ends of the forest edge, meeting the sand at Z = -13.5.
        let edge = Vec2::new(8.4, p.y.clamp(-12.8, -7.05));
        if p.distance_squared(edge) > (9.1_f32 - 8.4).powi(2) {
            return false;
        }
        // Allow headroom beside the two low pine crowns in flora.csv.
        return p.distance_squared(Vec2::new(10.08, -8.)) > 1.56_f32.powi(2)
            && p.distance_squared(Vec2::new(9.86, -9.98)) > 1.04_f32.powi(2);
    }
    true
}

pub fn clear(p: Vec2) -> bool {
    // Leave room for the player's feet along both sides and at the far end.
    surface(p) != 0 || pier_offset(p).max_element() <= -0.14 || beach_grass(p)
}

pub fn soft_ground(p: Vec2) -> bool {
    surface(p) == 1 && !pier(p)
}

pub fn ground(p: Vec2) -> f32 {
    let g = cell(p).clamp(Vec2::ZERO, Vec2::new((NX - 1) as f32, (NZ - 1) as f32));
    let x = (g.x as usize).min(NX - 2);
    let z = (g.y as usize).min(NZ - 2);
    let h = |i: usize| {
        let k = (z * NX + x + i) * 3;
        i16::from_le_bytes([GRID[k], GRID[k + 1]]) as f32 * 0.001
    };
    let t = g.x - x as f32;
    h(0).lerp(h(1), t)
        .lerp(h(NX).lerp(h(NX + 1), t), g.y - z as f32)
}

pub fn level(p: Vec2) -> f32 {
    // Let a stride bridge the lip at the foot of the pier, also from the sides.
    let t = (1. - pier_offset(p).max(Vec2::ZERO).length() / 0.38).max(0.);
    ground(p).lerp(WATER_Y + 0.30, t * t * (3. - 2. * t))
}

#[test]
fn grass_uses_the_same_height_grid_as_the_beach() {
    for iz in 0..72 {
        for ix in 0..190 {
            let p = Vec2::new(-9.8 + ix as f32 * 0.1, -6.35 - iz as f32 * 0.1);
            if beach_grass(p) {
                for step in [Vec2::X, Vec2::NEG_Y] {
                    let q = p + step * 0.02;
                    assert!((level(p) - level(q)).abs() < 0.04, "step at {p}");
                }
            }
        }
    }
}

// From the last step, across the beach past the gazebo, then along the pier.
#[cfg(test)]
pub const ROUTE: &[Vec2] = &[
    Vec2::new(-10.75, -9.7),
    Vec2::new(-10.75, -11.2),
    Vec2::new(-10.75, -13.1),
    Vec2::new(-7., -13.2),
    Vec2::new(-2.5, -13.8),
    Vec2::new(-2.5, -17.5),
    Vec2::new(-2.5, -23.9),
];

#[test]
fn survey_matches_the_shoreline_and_stair_foot() {
    assert!((ground(Vec2::new(-10.75, -9.65)) + 4.08).abs() < 0.002);
    assert!((ground(Vec2::new(-2.5, -18.5)) - WATER_Y).abs() < 0.005);
    assert!(ground(PIER) < WATER_Y);
    for z in [-10., -13., -16.] {
        for i in -90..60 {
            let p = Vec2::new(i as f32 * 0.1, z);
            assert!(soft_ground(p) && clear(p), "unexpected barrier at {p}");
        }
    }
    assert!(!clear(Vec2::new(-3.6, -20.)));
    assert!(!clear(Vec2::new(-2.5, -24.24)));
    assert!(!clear(Vec2::new(-2.5, -45.)));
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
    for p in [Vec2::new(-3.28, -17.23), Vec2::new(-1.72, -24.23), PIER] {
        assert!(pier(p) && !soft_ground(p));
        assert!((level(p) + 5.10).abs() < 0.001);
    }
    for z in 0..60 {
        for x in 0..130 {
            let p = Vec2::new(-3.8, -16.7) + Vec2::new(x as f32, -(z as f32)) * 0.02;
            for step in [Vec2::X, Vec2::Y] {
                let q = p + step * 0.02;
                if clear(p) && clear(q) {
                    assert!((level(p) - level(q)).abs() < 0.04, "step at {p}");
                }
            }
        }
    }
}
