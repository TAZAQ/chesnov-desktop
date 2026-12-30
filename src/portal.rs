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
    camera: Single<(Entity, Has<NoCpuCulling>), With<Camera3d>>,
) {
    let (id, warming) = *camera;
    let want = walk.opening.is_some_and(|t| t < 0.56);
    if want && !warming {
        commands.entity(id).insert(NoCpuCulling);
    } else if !want && warming {
        commands.entity(id).remove::<NoCpuCulling>();
    }
}

// The room has one glazed facade. Test a conservative box against the
// four planes through its edges and the eye. Include margin for wind.
fn through_glass(eye: Vec3, c: Vec3, r: Vec3) -> bool {
    let dz = eye.z - WINDOWS;
    if dz <= 0.05 {
        return true;
    }
    let depth = eye.z - c.z + r.z;
    if depth < dz {
        return false;
    }
    // Positive depth terms are largest at the farthest corner.
    let width = HALF_WIDTH + 0.12;
    (c.x - r.x - eye.x) * dz <= (width - eye.x) * depth
        && (eye.x - c.x - r.x) * dz <= (width + eye.x) * depth
        && (c.y - r.y - eye.y) * dz <= (3.65 - eye.y) * depth
        && (eye.y - c.y - r.y) * dz <= (eye.y + 0.15) * depth
}

fn clip(
    mut camera: Single<(&GlobalTransform, &mut VisibleEntities, Has<NoCpuCulling>), With<Camera3d>>,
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
    if eye.z <= WINDOWS + 0.05 {
        return;
    }
    visible.get_mut(TypeId::of::<Mesh3d>()).retain(|&entity| {
        let Ok((world, bounds)) = garden.get(entity) else {
            return true;
        };
        let m = world.affine();
        let c = m.transform_point3a(bounds.center);
        let r = m.matrix3.abs() * bounds.half_extents;
        through_glass(eye, c.into(), Vec3::from(r) + Vec3::splat(0.17))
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
