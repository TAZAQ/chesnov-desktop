//! The worktop is the moving root. Items resting on it, the monitor, the
//! light and their colliders share its transform. Only the legs telescope.
use crate::{
    handling::{Ball, Bodies, Hands, ball},
    walk::Walk,
    world::{Body, Object},
};
use bevy::{prelude::*, world_serialization::WorldInstanceReady};

#[derive(Clone, Copy)]
pub struct Desk {
    pub id: Entity,
    pub pose: Transform,
    pub base: f32,
    pub scale: f32,
}
impl Desk {
    pub fn extension(self) -> f32 {
        self.pose.translation.y - self.base
    }
    pub fn monitor(self) -> Vec3 {
        self.pose
            .transform_point(Vec3::new(0.005, 1.2725, -0.210) * self.scale)
    }
    pub fn near(self, at: Vec2) -> bool {
        let d = self.pose.rotation.inverse() * (Vec3::new(at.x, 0., at.y) - self.pose.translation);
        (d.xz().abs() - Vec2::new(1.185, 0.525) * self.scale)
            .max(Vec2::ZERO)
            .length()
            < 1.15
    }
    pub fn frame(self) -> impl Iterator<Item = (Body, Transform)> {
        let rise = self.extension() / self.scale;
        [-0.99, 0.99].into_iter().flat_map(move |x| {
            [
                ([0.126, 0.076, 0.892], -rise),
                ([0.124, 0.65 + rise, 0.162], -rise),
                ([0.134, 0.082, 0.81], 0.652),
            ]
            .map(|(size, y)| {
                (
                    Body::fixed(size.map(|v| v * self.scale)),
                    self.pose * Transform::from_translation(Vec3::new(x, y, 0.) * self.scale),
                )
            })
        })
    }
}

#[derive(Component)]
pub struct Joint {
    owner: Entity,
    travel: f32,
    rest: Quat,
}

pub fn link_parts(
    event: On<WorldInstanceReady>,
    mut commands: Commands,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    names: Query<&Name, Without<Mesh3d>>,
    roots: Query<&Transform, With<Object>>,
) {
    let Ok(parent) = parents.get(event.entity) else {
        return;
    };
    let owner = parent.parent();
    let Ok(root) = roots.get(owner) else { return };
    for id in children.iter_descendants(event.entity) {
        let Ok(name) = names.get(id) else { continue };
        let travel = if name.starts_with("Level shoe ") {
            1.
        } else if name.starts_with("Level sleeve ") {
            0.5
        } else if name.starts_with("Caster base ") {
            0.
        } else {
            continue;
        };
        commands.entity(id).insert(Joint {
            owner,
            travel,
            rest: root.rotation,
        });
    }
}

pub fn align(
    walk: Res<Walk>,
    roots: Query<&Transform, (With<Object>, Without<Joint>)>,
    mut pieces: Query<(&Joint, &mut Transform)>,
) {
    for (joint, mut t) in &mut pieces {
        let Ok(root) = roots.get(joint.owner) else {
            continue;
        };
        if joint.travel == 0. {
            t.set_if_neq(Transform::from_rotation(
                root.rotation.inverse() * joint.rest,
            ));
        } else if let Some(desk) = walk.room.desk.filter(|d| d.id == joint.owner) {
            let height = (root.translation.y - desk.base) / desk.scale;
            t.set_if_neq(Transform::from_xyz(0., -height * joint.travel, 0.));
        }
    }
}

#[derive(Default)]
pub struct Motor(f32);
impl Motor {
    fn step(&mut self, axis: f32, height: f32, dt: f32) -> f32 {
        // A three-stage drive with a short start/stop ramp and hard limits.
        self.0 += (0.08 * axis - self.0).clamp(-0.45 * dt, 0.45 * dt);
        (height + dt * self.0).clamp(-0.076, 0.4) - height
    }
}

fn obstructed(
    desk: Desk,
    step: f32,
    bodies: &Bodies,
    parts: &[(Body, Transform)],
    sphere: Vec3,
) -> bool {
    let moving = |id: Entity, parent: Option<&ChildOf>| {
        id == desk.id || parent.is_some_and(|p| p.parent() == desk.id)
    };
    let collision = |shape: Body, pose: Transform| {
        let mut next = pose;
        // A short probe compensates for the 1 mm tolerance on shared edges.
        next.translation.y += step + step.signum() * 0.0015;
        let closer =
            |at: Transform| ball::overlap(sphere, shape, at).map_or(0., |(_, depth)| depth);
        let riding = sphere.y >= pose.translation.y + shape.size[1] + ball::RADIUS - 0.002;
        next.translation.y + shape.size[1] > 3.39
            || (!riding && closer(next) > closer(pose) + 0.00001)
            || bodies.iter().any(|(id, b, t, parent)| {
                if moving(id, parent) {
                    return false;
                }
                let other = t.compute_transform();
                shape.overlaps(next, *b, other) && !shape.overlaps(pose, *b, other)
            })
    };
    // Both feet and the telescoping posts are anchored at floor height.
    // The brackets, display and keyboard travel with the worktop.
    let top_blocked = parts
        .iter()
        .any(|&(b, pose)| pose.translation.y > desk.base + 0.001 && collision(b, pose));
    top_blocked
        || bodies
            .iter()
            .any(|(id, b, t, parent)| moving(id, parent) && collision(*b, t.compute_transform()))
}

pub fn drive(
    (keys, time, window): (Res<ButtonInput<KeyCode>>, Res<Time>, Single<&Window>),
    mut walk: ResMut<Walk>,
    hands: Res<Hands>,
    mut motor: Local<Motor>,
    bodies: Bodies,
    mut roots: Query<&mut Transform, With<Object>>,
    mut sphere: Single<&mut Transform, (With<Ball>, Without<Object>)>,
) {
    let Some(desk) = walk.room.desk else { return };
    let active = window.focused
        && walk.opening.is_none()
        && !hands.busy()
        && !keys.just_pressed(KeyCode::F5)
        && walk.indoors()
        && desk.near(walk.position);
    let dir = f32::from(keys.pressed(KeyCode::PageUp)) - f32::from(keys.pressed(KeyCode::PageDown));
    if !active || (dir == 0. && motor.0 == 0.) {
        motor.0 = 0.;
        if walk.lift_blocked {
            walk.lift_blocked = false
        }
        return;
    }
    let dy = motor.step(
        dir,
        desk.extension() / desk.scale,
        time.delta_secs().min(0.05),
    ) * desk.scale;
    if dy.abs() < 1e-7 {
        return;
    }
    let blocked = obstructed(desk, dy, &bodies, &walk.room.desk_parts, sphere.translation);
    if walk.lift_blocked != blocked {
        walk.lift_blocked = blocked
    }
    if blocked {
        motor.0 = 0.;
        return;
    }
    let Ok(mut root) = roots.get_mut(desk.id) else {
        return;
    };
    let local = desk.pose.rotation.inverse() * (sphere.translation - desk.pose.translation);
    if local.x.abs() < 1.185 * desk.scale
        && local.z.abs() < 0.525 * desk.scale
        && (local.y - 0.806 * desk.scale - ball::RADIUS).abs() < 0.002
    {
        sphere.translation.y += dy;
    }
    root.translation.y += dy;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn motor_respects_both_limits_and_coasts_to_a_stop() {
        let mut motor = Motor::default();
        let dt = 1. / 60.;
        let mut h = motor.step(1., 0., dt);
        assert!(h > 0. && h < 0.08 * dt);
        for _ in 0..21 {
            h += motor.step(1., h, dt);
        }
        let old = h;
        for _ in 0..18 {
            h += motor.step(0., h, dt);
        }
        assert!(h > old && h - old < 0.01 && motor.0 == 0.);
        for _ in 0..420 {
            h += motor.step(1., h, dt);
        }
        assert!((h - 0.4).abs() < 1e-6);
        for _ in 0..480 {
            h += motor.step(-1., h, dt);
        }
        assert!((h + 0.076).abs() < 1e-6);
    }

    #[test]
    fn an_obstruction_stops_only_the_unsafe_direction() {
        let mut world = World::new();
        let id = world
            .spawn((
                Body {
                    gap: 0.732,
                    ..Body::fixed([2.37, 0.806, 1.05])
                },
                GlobalTransform::IDENTITY,
            ))
            .id();
        let desk = Desk {
            id,
            pose: Transform::IDENTITY,
            base: 0.,
            scale: 1.,
        };
        world
            .run_system_once(move |bodies: Bodies| {
                let parts = desk.frame().collect::<Vec<_>>();
                let stop = |dy, center| obstructed(desk, dy, &bodies, &parts, center);
                let under = Vec3::Y * (0.732 - ball::RADIUS);
                let rider = Vec3::Y * (0.806 + ball::RADIUS);
                assert!(stop(-0.002, under));
                assert!(!stop(0.002, under));
                assert!(!stop(0.002, rider));
                assert!(!stop(-0.002, rider));
                assert!(stop(-0.002, Vec3::new(0.99, 0.652 - ball::RADIUS, 0.31)));
            })
            .unwrap();
        world.spawn((Body::fixed([0.2, 0.732, 0.2]), GlobalTransform::IDENTITY));
        world
            .run_system_once(move |bodies: Bodies| {
                assert!(obstructed(desk, -0.002, &bodies, &[], Vec3::ZERO));
                assert!(!obstructed(desk, 0.002, &bodies, &[], Vec3::ZERO));
            })
            .unwrap();
    }
}
