//! Rasterize the embedded quilt and pillows once, in bed-local metres.
use super::ASSETS;
use bevy::prelude::*;
use std::sync::LazyLock;

const ROW: usize = 81;
const COUNT: usize = ROW * 111;
const MATTRESS: f32 = 0.542;
const CENTER: Vec2 = Vec2::new(40., 55.);

static TOP: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let (_, bytes) = ASSETS
        .iter()
        .find(|(path, _)| *path == "furniture/bed.glb")
        .expect("bed model");
    let glb = gltf::Gltf::from_slice(bytes).expect("embedded bed");
    let mut heights = vec![MATTRESS; COUNT];
    // The wooden frame has its own collider. Only sample the linens.
    for p in glb.meshes().skip(1).flat_map(|m| m.primitives()) {
        let reader = p.reader(|_| glb.blob.as_deref());
        let points: Vec<_> = reader
            .read_positions()
            .expect("linen vertices")
            .map(|p| Vec3::from(p) - Vec3::new(-2.735, 0., 4.05))
            .collect();
        let indices: Vec<_> = reader
            .read_indices()
            .expect("linen triangles")
            .into_u32()
            .collect();
        for tri in indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| points[i as usize]);
            let [u, v, w] = [a, b, c].map(|p| p.xz() * 50. + CENTER);
            let area = (v - u).perp_dot(w - u);
            if area.abs() < 1e-6 {
                continue;
            }
            let lo = u.min(v).min(w).ceil().as_uvec2();
            let hi = u.max(v).max(w).floor().as_uvec2().min(UVec2::new(80, 110));
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let d = Vec2::new(x as f32, y as f32) - u;
                    let s = d.perp_dot(w - u) / area;
                    let t = (v - u).perp_dot(d) / area;
                    if s >= -1e-5 && t >= -1e-5 && s + t <= 1.00001 {
                        let top = &mut heights[y as usize * ROW + x as usize];
                        *top = top.max(a.y + s * (b.y - a.y) + t * (c.y - a.y));
                    }
                }
            }
        }
    }
    heights
});

// The highest contact under a rigid base keeps small objects out of folds.
pub(super) fn support(at: Vec2, half: Vec2, yaw: f32, round: bool) -> f32 {
    let mut height = MATTRESS;
    let rotation = Mat2::from_angle(-yaw);
    let point = |d: Vec2| {
        let p = ((at + rotation * d) * 50. + CENTER)
            .round()
            .as_uvec2()
            .min(UVec2::new(80, 110));
        TOP[p.y as usize * ROW + p.x as usize]
    };
    for z in -4..=4 {
        for x in -4..=4 {
            let d = Vec2::new(x as f32, z as f32) * 0.25;
            if !round || d.length_squared() <= 1. {
                height = height.max(point(d * half));
            }
        }
    }
    height
}
