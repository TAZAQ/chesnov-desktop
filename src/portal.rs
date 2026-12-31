//! Cull only the garden's camera draws. Preserve geometry and shadow casters.
use crate::walk::{HALF_WIDTH, WINDOWS};
use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{NoCpuCulling, VisibilitySystems, VisibleEntities},
    },
    prelude::*,
};
use std::any::TypeId;

#[derive(Component)]
pub struct Exterior;

#[cfg(test)]
#[derive(Resource)]
pub struct Bypass;

pub fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (
            warm_up.before(VisibilitySystems::CheckVisibility),
            clip.after(VisibilitySystems::CheckVisibility),
        ),
    );
}

// While looking up, let Bevy prepare outdoor materials and pipelines.
// The GPU still culls offscreen meshes. Restore CPU culling before the
// turn to the windows, including when the player skips the opening.
fn warm_up(
    mut commands: Commands,
    walk: Res<crate::Walk>,
    shore: Single<&crate::water::Shore>,
    camera: Single<(Entity, Has<NoCpuCulling>), With<IsDefaultUiCamera>>,
) {
    let (id, warming) = *camera;
    let want = walk.opening.is_some_and(|t| t < 0.56) || shore.warming();
    if want && !warming {
        commands.entity(id).insert(NoCpuCulling);
    } else if !want && warming {
        commands.entity(id).remove::<NoCpuCulling>();
    }
}

// Transform each opening to local coordinates, where the normal faces
// +Z into the room. Keep meshes touching any of its four edge planes.
fn portal(eye: Vec3, c: Vec3, r: Vec3, width: f32, bottom: f32, top: f32) -> bool {
    let dz = eye.z;
    if dz <= 0.05 {
        return true;
    }
    // Outside the span of a narrow opening the near corner can be
    // the most permissive one, e.g. looking back through the porch.
    let far = dz - c.z + r.z;
    let near = (dz - c.z - r.z).max(dz);
    let extent = |edge: f32| edge * if edge >= 0. { far } else { near };
    far >= dz
        && (c.x - r.x - eye.x) * dz <= extent(width - eye.x)
        && (eye.x - c.x - r.x) * dz <= extent(width + eye.x)
        && (c.y - r.y - eye.y) * dz <= extent(top - eye.y)
        && (eye.y - c.y - r.y) * dz <= extent(eye.y - bottom)
}

fn through_glass(eye: Vec3, c: Vec3, r: Vec3) -> bool {
    let front = Vec3::Z * WINDOWS;
    portal(eye - front, c - front, r, HALF_WIDTH + 0.12, -0.15, 3.65)
}

fn openings(eye: Vec3, c: Vec3, r: Vec3) -> bool {
    let rear = |p: Vec3| Vec3::new(p.x - crate::garden::DOOR, p.y, crate::walk::BACK - p.z);
    let west = |p: Vec3| Vec3::new(p.z - 1.79, p.y, p.x + HALF_WIDTH);
    let sleep = |p: Vec3| Vec3::new(p.z - 6.71, p.y, p.x + HALF_WIDTH);
    let bath = |p: Vec3| Vec3::new(p.z - 6.60, p.y, crate::garden::BATH_EAST - p.x);
    through_glass(eye, c, r)
        || portal(sleep(eye), sleep(c), r.zyx(), 0.83, 0.96, 2.55)
        || portal(bath(eye), bath(c), r.zyx(), 0.57, 1.66, 2.64)
        || portal(rear(eye), rear(c), r, 0.83, -0.13, 2.52)
        || portal(west(eye), west(c), r.zyx(), 3.12, 2.23, 3.16)
}
// From outside, the opaque walls work in reverse. Reject a garden
// box only when its whole projection lies inside a solid wall panel.
// Inside a rectangle at both depths implies inside throughout the box.
fn behind_wall(eye: Vec3, c: Vec3, r: Vec3) -> bool {
    let covers = |distance: f32,
                  depth: f32,
                  radius: f32,
                  source: Vec2,
                  delta: Vec2,
                  extent: Vec2,
                  panel: Rect| {
        let near = depth - radius;
        distance > 0.
            && near > distance
            && [near, depth + radius].into_iter().all(|d| {
                let k = distance / d;
                panel.contains(source + (delta - extent) * k)
                    && panel.contains(source + (delta + extent) * k)
            })
    };
    let delta = c - eye;
    let side = eye.x.signum();
    if eye.x.abs() > 4.7
        && covers(
            eye.x.abs() - 4.58,
            -delta.x * side,
            r.x,
            eye.zy(),
            delta.zy(),
            r.zy(),
            Rect::new(-1.98, 0.02, 4.18, if side < 0. { 2.30 } else { 3.42 }),
        )
    {
        return true;
    }
    let back = |x1, x2| {
        covers(
            eye.z - 8.79,
            -delta.z,
            r.z,
            eye.xy(),
            delta.xy(),
            r.xy(),
            Rect::new(x1, 0.02, x2, 3.42),
        )
    };
    eye.z > 8.9 && (back(-4.46, 1.71) || back(3.21, 4.46))
}

fn clip(
    mut camera: Single<
        (&GlobalTransform, &mut VisibleEntities, Has<NoCpuCulling>),
        With<IsDefaultUiCamera>,
    >,
    garden: Query<(&GlobalTransform, &Aabb), With<Exterior>>,
    #[cfg(test)] bypass: Option<Res<Bypass>>,
) {
    #[cfg(test)]
    if bypass.is_some() {
        return;
    }
    let (tf, visible, warming) = &mut *camera;
    if *warming {
        return;
    }
    let eye = tf.translation();
    let inside = crate::garden::indoors(eye.xz());
    if !inside && eye.x.abs() <= 4.7 && eye.z <= 5.7 {
        return;
    }
    visible.get_mut(TypeId::of::<Mesh3d>()).retain(|&entity| {
        let Ok((world, bounds)) = garden.get(entity) else {
            return true;
        };
        let m = world.affine();
        let c = m.transform_point3a(bounds.center);
        let r = m.matrix3.abs() * bounds.half_extents;
        let r = Vec3::from(r) + Vec3::splat(0.17);
        if inside {
            openings(eye, c.into(), r)
        } else {
            !behind_wall(eye, c.into(), r)
        }
    })
}

#[test]
fn keep_edge_and_above_moving_crowns() {
    let eye = Vec3::new(0., 1.55, 3.);
    let r = Vec3::splat(0.5);
    assert!(through_glass(eye, Vec3::new(0., 0., -7.), r));
    assert!(!through_glass(eye, Vec3::new(0., 0., 12.), r));
    assert!(!through_glass(eye, Vec3::new(9., 0., 0.), r));
    assert!(!through_glass(eye, Vec3::new(-16., 1., -5.), r));
    assert!(through_glass(eye, Vec3::new(-7.6, 1., -5.), r));
    assert!(through_glass(
        Vec3::new(3., 1.55, -4.),
        Vec3::new(7., 0., 8.),
        r
    ));
}
#[test]
fn keep_door_window_and_ridge_views() {
    let r = Vec3::splat(0.1);
    let rear = Vec3::new(2.46, 1.6, 11.2);
    assert!(!behind_wall(rear, Vec3::new(2.46, 1.45, -8.), r));
    assert!(behind_wall(
        Vec3::new(-2., 1.66, 9.),
        Vec3::new(-3., 2., -8.),
        r
    ));
    let west = Vec3::new(-6., 1.5, 0.);
    assert!(behind_wall(west, Vec3::new(7., 0.2, 0.), r));
    assert!(!behind_wall(west, Vec3::new(7., 10., 0.), r));
    let inside = Vec3::new(2.46, 1.55, 3.2);
    assert!(openings(inside, Vec3::new(2.5, 1.95, 11.2), r));
    assert!(openings(inside, Vec3::new(-7., 3., 1.), r));
}
