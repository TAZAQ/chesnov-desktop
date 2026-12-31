//! Ground samples for the extended beach and pier, baked by scripts/foreshore.py.
use bevy::prelude::*;

pub const WATER_Y: f32 = -5.4;
const NX: usize = 361;
const NZ: usize = 275;
const GRID: &[u8; 3 * NX * NZ] = include_bytes!("../assets/lake.bin");

// Sampled every 10 cm eastward and downhill (-Z). The pier is flat above the shore.
fn cell(p: Vec2) -> Vec2 {
    Vec2::new(20. + p.x, 5.4 - p.y) * 10.
}

fn surface(p: Vec2) -> u8 {
    let q = cell(p).round();
    if q.x < 0. || q.x >= NX as f32 || q.y < 0. || q.y >= NZ as f32 {
        return 0;
    }
    GRID[(q.y as usize * NX + q.x as usize) * 3 + 2]
}

fn pier_offset(p: Vec2) -> Vec2 {
    (p - Vec2::new(-2.50, -20.73)).abs() - Vec2::new(0.78, 3.5)
}

pub fn pier(p: Vec2) -> bool {
    pier_offset(p).max_element() <= 0.
}

pub fn clear(p: Vec2) -> bool {
    surface(p) != 0 || ((p.x + 2.50).abs() <= 0.64 && (-24.10..=-17.23).contains(&p.y))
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

// From the last riser across the sand to the end of the pier.
#[cfg(test)]
pub const ROUTE: &[Vec2] = &[
    Vec2::new(-10.75, -9.69),
    Vec2::new(-10.75, -10.35),
    Vec2::new(-7.3, -10.65),
    Vec2::new(-4.2, -12.1),
    Vec2::new(-2.50, -14.9),
    Vec2::new(-2.50, -17.5),
    Vec2::new(-2.50, -23.95),
];

#[test]
fn rendered_pier_matches_the_walkable_deck() {
    let shore = gltf::Gltf::open("assets/world/nature/lake-shore.glb").unwrap();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for node in shore.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        for part in mesh.primitives() {
            if part
                .material()
                .name()
                .is_some_and(|s| s.starts_with("Silvered oak "))
            {
                let at = Mat4::from_cols_array_2d(&node.transform().matrix());
                let bounds = part.bounding_box();
                lo = lo.min(at.transform_point3(bounds.min.into()));
                hi = hi.max(at.transform_point3(bounds.max.into()));
            }
        }
    }
    for corner in [lo, hi] {
        assert!(
            pier_offset(corner.xz()).abs().max_element() < 0.04,
            "{corner}"
        );
    }
    assert!((level((lo + hi).xz() * 0.5) - hi.y).abs() < 0.01);
}

#[test]
fn beach_opens_across_the_last_turn() {
    let pier = Vec2::new(-2.50, -16.63);
    for (a, b) in [
        (ROUTE[0], Vec2::new(-10.75, -15.2)),
        (ROUTE[1], pier),
        (Vec2::new(-8., -10.), Vec2::new(3.2, -10.)),
        (Vec2::new(-11.55, -15.63), Vec2::new(6.60, -15.63)),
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
    for p in &ROUTE[..5] {
        assert!(soft_ground(*p), "sand lost at {p}");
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
    assert!(soft_ground(Vec2::new(-2.50, -16.33)));
    assert!(pier(Vec2::new(-2.50, -20.63)));
    assert!(!clear(Vec2::new(-4.15, -20.63)));
    assert!(!clear(Vec2::new(-2.50, -24.33)));
    for z in 0..60 {
        for x in 0..130 {
            let p = Vec2::new(-3.80, -16.73) + Vec2::new(x as f32, -(z as f32)) * 0.02;
            for step in [Vec2::X, Vec2::Y] {
                let q = p + step * 0.02;
                if clear(p) && clear(q) {
                    assert!((level(p) - level(q)).abs() < 0.04, "step at {p}");
                }
            }
        }
    }
}
