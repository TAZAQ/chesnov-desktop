//! Small object sandbox. Held bodies have one kinematic driver. The ball
//! integrates in FixedUpdate, independent of input and render frequency.
use crate::{
    walk::{BACK, HALF_WIDTH, RADIUS, WINDOWS, Walk},
    world::{Body, Mode, Object},
};
use bevy::prelude::*;

#[derive(Resource, Default)]
pub struct Hands {
    pub enabled: bool,
    held: Option<Grip>,
}

struct Grip {
    entity: Entity,
    offset: Vec3,
    spin: f32,
}

pub fn install(app: &mut App) {
    app.init_resource::<Hands>()
        .add_systems(
            Update,
            (toggle, drag, launch)
                .chain()
                .after(crate::input)
                .before(crate::present),
        )
        .add_systems(FixedUpdate, step_ball);
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    (mut hands, walk): (ResMut<Hands>, Res<Walk>),
    window: Single<&Window>,
    mut commands: Commands,
    balls: Query<Entity, With<Ball>>,
) {
    if window.focused
        && keys.just_pressed(KeyCode::F2)
        && walk.opening.is_none()
        && walk.focus <= 0.
    {
        hands.enabled = !hands.enabled;
        if !hands.enabled {
            for id in &balls {
                commands.entity(id).despawn();
            }
        }
    }
    if !hands.enabled || !window.focused || keys.any_just_pressed([KeyCode::KeyR, KeyCode::F5]) {
        hands.held = None;
    }
}

impl Body {
    // Inertia about the vertical centre line, homogeneous box or cylinder.
    fn yaw_inertia(self) -> f32 {
        if self.round {
            0.5 * self.kg * self.half().x.powi(2)
        } else {
            self.kg * (self.size[0].powi(2) + self.size[2].powi(2)) / 12.
        }
    }
    fn extent(self, pose: Transform, n: Vec3) -> f32 {
        if self.round {
            self.half().x
        } else {
            (pose.rotation.inverse() * n).abs().dot(self.half())
        }
    }
    fn overlaps(self, a: Transform, other: Self, b: Transform) -> bool {
        if a.translation.y + self.size[1] <= b.translation.y + 0.001
            || b.translation.y + other.size[1] <= a.translation.y + 0.001
        {
            return false;
        }
        let delta = b.translation - a.translation;
        let axes = [
            a.rotation * Vec3::X,
            a.rotation * Vec3::Z,
            b.rotation * Vec3::X,
            b.rotation * Vec3::Z,
        ];
        if self.round && other.round {
            return delta.xz().length() < self.half().x + other.half().x;
        }
        if self.round || other.round {
            let (rect, cylinder, d) = if self.round {
                (other, self, b.rotation.inverse() * delta)
            } else {
                (self, other, a.rotation.inverse() * delta)
            };
            return (d.xz().abs() - rect.half().xz()).max(Vec2::ZERO).length() < cylinder.half().x;
        }
        axes.into_iter()
            .all(|n| delta.dot(n).abs() < self.extent(a, n) + other.extent(b, n))
    }
    fn fits(self, pose: Transform, support: Self, base: Transform) -> bool {
        [Vec3::X, Vec3::Z].into_iter().all(|axis| {
            let n = base.rotation * axis;
            (pose.translation - base.translation).dot(n).abs() + self.extent(pose, n)
                <= support.extent(base, n)
        })
    }
    fn hit(self, t: Transform, ray: Ray3d) -> Option<f32> {
        let local = t.rotation.inverse() * (ray.origin - t.translation);
        let d = t.rotation.inverse() * ray.direction.as_vec3();
        let h = self.half();
        let mut enter = 0_f32;
        let mut exit = 3.0_f32;
        for i in 0..3 {
            let p = local[i] - if i == 1 { h.y } else { 0. };
            if d[i].abs() < 1e-6 {
                if p.abs() > h[i] {
                    return None;
                }
                continue;
            }
            let a = (-h[i] - p) / d[i];
            let b = (h[i] - p) / d[i];
            enter = enter.max(a.min(b));
            exit = exit.min(a.max(b));
        }
        (enter <= exit).then_some(enter)
    }
}

type Bodies<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static Body,
        &'static GlobalTransform,
        Option<&'static ChildOf>,
    ),
    With<Object>,
>;

fn drag(
    mut commands: Commands,
    window: Single<&Window>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    (keys, buttons, time): (
        Res<ButtonInput<KeyCode>>,
        Res<ButtonInput<MouseButton>>,
        Res<Time>,
    ),
    (mut hands, walk): (ResMut<Hands>, Res<Walk>),
    bodies: Bodies,
    mut transforms: Query<&mut Transform, With<Object>>,
) {
    if !hands.enabled || !window.focused || !walk.indoors() || !buttons.pressed(MouseButton::Left) {
        hands.held = None;
        return;
    }
    let cursor = if buttons.pressed(MouseButton::Right) {
        window.resolution.size() * 0.5
    } else if let Some(cursor) = window.cursor_position() {
        cursor
    } else {
        return;
    };
    let Ok(ray) = camera.0.viewport_to_world(camera.1, cursor) else {
        return;
    };
    if buttons.just_pressed(MouseButton::Left) {
        hands.held = bodies
            .iter()
            .filter_map(|(id, body, global, _)| {
                let d = body.hit(global.compute_transform(), ray)?;
                Some((d, id, body.mode, global))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .and_then(|(d, id, mode, pose)| {
                (mode != Mode::Fixed).then(|| Grip {
                    entity: id,
                    offset: ray.get_point(d) - pose.translation(),
                    spin: 0.,
                })
            });
    }
    let Some(grip) = hands.held.as_mut() else {
        return;
    };
    let Ok((id, b, global, old_parent)) = bodies.get(grip.entity) else {
        hands.held = None;
        return;
    };
    if ray.direction.y >= -0.01 {
        return;
    }
    let dt = time.delta_secs().min(1. / 30.);
    let turn = f32::from(keys.pressed(KeyCode::KeyQ)) - f32::from(keys.pressed(KeyCode::KeyE));
    let torque = if b.mode == Mode::Carry { 0.18 } else { 8. };
    let accel = (torque / b.yaw_inertia()).min(50.);
    grip.spin += (turn * 2.35 - grip.spin).clamp(-accel * dt, accel * dt);
    let mut desired = global.compute_transform();
    desired.rotate_y(grip.spin * dt);
    let aim = |y: f32| {
        let t = (y + grip.offset.y - ray.origin.y) / ray.direction.y;
        ray.get_point(t) - grip.offset
    };
    let mut support = None;
    if b.mode == Mode::Carry {
        let mut highest = -1.;
        for (base, other, g, _) in &bodies {
            if !other.surface || base == id {
                continue;
            }
            let y = g.translation().y + other.size[1];
            let target = Transform {
                translation: aim(y),
                ..desired
            };
            if y > highest && b.fits(target, *other, g.compute_transform()) {
                highest = y;
                support = Some((base, *g));
                desired = target;
            }
        }
        // Keep handheld electronics on a valid tabletop.
        if support.is_none() {
            return;
        }
    } else {
        let delta = aim(desired.translation.y) - desired.translation;
        let speed = (8. / b.kg.sqrt()).min(2.5);
        desired.translation += delta.clamp_length_max(speed * dt);
    }
    let pos = desired.translation;
    let dx = b.extent(desired, Vec3::X);
    let dz = b.extent(desired, Vec3::Z);
    if pos.x.abs() + dx > HALF_WIDTH
        || pos.z - dz < WINDOWS
        || pos.z + dz > BACK
        || pos.distance(ray.origin) > 3.2
        || b.blocks(desired, walk.position, RADIUS)
    {
        return;
    }
    for (other, shape, g, parent) in &bodies {
        if other == id
            || parent.is_some_and(|p| p.parent() == id)
            || support.is_some_and(|(s, _)| s == other)
        {
            continue;
        }
        if b.overlaps(desired, *shape, g.compute_transform()) {
            return;
        }
    }
    if let Some((parent, g)) = support {
        desired = GlobalTransform::from(desired).reparented_to(&g);
        if old_parent.is_none_or(|old| old.parent() != parent) {
            commands.entity(id).insert(ChildOf(parent));
        }
    }
    if let Ok(mut transform) = transforms.get_mut(id) {
        transform.set_if_neq(desired);
    }
}

const BALL_RADIUS: f32 = 0.07;
const BALL_MASS: f32 = 0.16;

#[derive(Component)]
struct Ball {
    velocity: Vec3,
    spin: Vec3,
    age: f32,
}

fn launch(
    keys: Res<ButtonInput<KeyCode>>,
    hands: Res<Hands>,
    walk: Res<Walk>,
    window: Single<&Window>,
    mut commands: Commands,
    balls: Query<Entity, With<Ball>>,
    (mut meshes, mut materials): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>),
) {
    if !hands.enabled || !window.focused || !keys.just_pressed(KeyCode::KeyG) || !walk.indoors() {
        return;
    }
    let eye = walk.camera();
    let dir = eye.forward().as_vec3();
    let start = eye.translation + dir * 0.28;
    if start.x.abs() > HALF_WIDTH - BALL_RADIUS
        || start.z < WINDOWS + BALL_RADIUS
        || start.z > BACK - BALL_RADIUS
    {
        return;
    }
    for id in &balls {
        commands.entity(id).despawn();
    }
    let mut mesh = Sphere::new(BALL_RADIUS).mesh().uv(64, 64);
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    {
        let colors: Vec<_> = positions
            .iter()
            .map(|&[_, y, _]| {
                let stripe = (y / BALL_RADIUS).abs();
                if stripe < 0.125 || (0.18..0.23).contains(&stripe) {
                    [0.98f32, 0.87, 0.59, 1.]
                } else {
                    [0.86, 0.124, 0.036, 1.]
                }
            })
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    let impulse = dir * 0.96 + Vec3::Y * 0.30;
    let inertia = 0.4 * BALL_MASS * BALL_RADIUS.powi(2);
    commands.spawn((
        Ball {
            velocity: impulse / BALL_MASS,
            spin: (Vec3::Y * 0.006).cross(impulse) / inertia,
            age: 0.,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(materials.add(StandardMaterial {
            perceptual_roughness: 0.56,
            ..default()
        })),
        Transform::from_translation(start).with_rotation(Quat::from_rotation_z(-0.49)),
    ));
}

impl Ball {
    fn contact(&mut self, pos: &mut Vec3, n: Vec3, depth: f32) {
        if depth <= 0. {
            return;
        }
        *pos += n * depth;
        let speed = self.velocity.dot(n);
        if speed >= 0. {
            return;
        }
        let tangent = self.velocity - n * speed;
        let bounce = if speed < -0.34 { 0.64 } else { 0. };
        self.velocity = tangent * 0.977 - speed * n * bounce;
        self.spin = self.spin.lerp(n.cross(tangent) / BALL_RADIUS, 0.12);
    }

    fn step(&mut self, t: &mut Transform, dt: f32, room: &crate::world::Room) {
        // Keep substeps shorter than the radius even near the narrow door.
        let steps =
            ((self.velocity.length() * dt / (BALL_RADIUS * 0.45)).ceil() as usize).clamp(1, 12);
        let h = dt / steps as f32;
        let p = &mut t.translation;
        for _ in 0..steps {
            self.velocity.y -= 9.81 * h;
            *p += self.velocity * h;
            t.rotation = (Quat::from_scaled_axis(self.spin * h) * t.rotation).normalize();
            self.contact(p, Vec3::Y, BALL_RADIUS - p.y);
            self.contact(p, Vec3::NEG_Y, p.y + BALL_RADIUS - 3.4);
            self.contact(p, Vec3::NEG_X, p.x + BALL_RADIUS - HALF_WIDTH);
            self.contact(p, Vec3::X, BALL_RADIUS - HALF_WIDTH - p.x);
            if p.x.abs() > crate::walk::OPENING - BALL_RADIUS || p.y > 2.65 {
                self.contact(p, Vec3::Z, WINDOWS + BALL_RADIUS - p.z);
            }
            if (p.x - crate::garden::DOOR).abs() > 0.56 || p.y > 2.25 {
                self.contact(p, Vec3::NEG_Z, p.z + BALL_RADIUS - BACK);
            }
            for &(body, base) in &room.solids {
                let half = body.half();
                let local = base.rotation.inverse() * (*p - base.translation) - Vec3::Y * half.y;
                let closest = if body.round {
                    let xz = local.xz().clamp_length_max(half.x);
                    Vec3::new(xz.x, local.y.clamp(-half.y, half.y), xz.y)
                } else {
                    local.clamp(-half, half)
                };
                let delta = local - closest;
                if let Some(n) = delta.try_normalize() {
                    self.contact(p, base.rotation * n, BALL_RADIUS - delta.length());
                }
            }
        }
        self.age += dt;
    }
}

fn step_ball(
    mut commands: Commands,
    time: Res<Time<Fixed>>,
    walk: Res<Walk>,
    mut balls: Query<(Entity, &mut Ball, &mut Transform)>,
) {
    for (id, mut ball, mut t) in &mut balls {
        ball.step(&mut t, time.delta_secs(), &walk.room);
        if ball.age > 12. || t.translation.z < WINDOWS || t.translation.z > BACK {
            commands.entity(id).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn object(kg: f32, size: [f32; 3]) -> Body {
        Body {
            kg,
            size,
            mode: Mode::Slide,
            surface: false,
            round: false,
        }
    }
    #[test]
    fn mass_and_shape_affect_turning() {
        let one = object(1., [0.1, 0.2, 0.3]);
        let mut heavy = one;
        heavy.kg *= 3.;
        assert!((heavy.yaw_inertia() / one.yaw_inertia() - 3.).abs() < 1e-5);
        let mut wide = one;
        wide.size[0] *= 2.;
        wide.size[2] *= 2.;
        assert!((wide.yaw_inertia() / one.yaw_inertia() - 4.).abs() < 1e-5);
    }
    #[test]
    fn rotated_contact_and_support() {
        let table = object(24., [0.94, 0.4641, 1.64]);
        let chair = object(14., [0.70, 0.9, 0.7]);
        let pose = Transform::from_xyz(0.94, 0., 0.);
        assert!(!chair.overlaps(pose, table, Transform::IDENTITY));
        assert!(chair.overlaps(
            pose,
            table,
            Transform::from_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
        ));
        assert!(!chair.fits(pose, table, Transform::IDENTITY));
    }
    #[test]
    fn ball_bounces_and_settles_on_table() {
        let mut t = Transform::from_xyz(2.10, 1.7, 1.3);
        let mut ball = Ball {
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
            age: 0.,
        };
        let room = crate::world::Room::initial();
        let mut bounced = false;
        for _ in 0..300 {
            ball.step(&mut t, 1. / 60., &room);
            assert!(t.translation.y >= 0.49 + BALL_RADIUS - 0.001);
            bounced |= ball.velocity.y > 1.;
        }
        assert!(bounced);
        assert!(ball.velocity.length() < 0.01);
        assert!((t.translation.y - 0.4901 - BALL_RADIUS).abs() < 0.001);
    }

    #[test]
    #[ignore = "drive the actual cursor ray, light and ball on the GPU"]
    fn check_hands() {
        use bevy::ecs::system::RunSystemOnce;
        let (mut app, handle) = crate::preview::loaded_offscreen();
        let win = app
            .world_mut()
            .spawn(Window {
                focused: true,
                resolution: (5120, 2160).into(),
                ..default()
            })
            .id();
        *app.world_mut().resource_mut::<Walk>() = Walk {
            position: Vec2::new(2.99, 2.02),
            yaw: crate::walk::LAPTOP_YAW,
            pitch: -0.635,
            hud: false,
            ..default()
        };
        for _ in 0..18 {
            app.update();
        }
        fn pose(w: &mut World, id: &str) -> Transform {
            w.query::<(&Object, &GlobalTransform)>()
                .iter(w)
                .find(|(k, _)| k.0 == id)
                .unwrap()
                .1
                .compute_transform()
        }
        let w = app.world_mut();
        let phone = pose(w, "phone");
        let laptop = pose(w, "laptop");
        let mut mode = w.resource_mut::<ButtonInput<KeyCode>>();
        mode.press(KeyCode::F2);
        mode.press(KeyCode::KeyQ);
        w.run_system_once(toggle).unwrap();
        assert!(w.resource::<Hands>().enabled);
        let view = |w: &mut World, position: Vec3| {
            let (camera, t) = w
                .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
                .single(w)
                .unwrap();
            let pt = camera.world_to_viewport(t, position).unwrap();
            w.get_mut::<Window>(win)
                .unwrap()
                .set_cursor_position(Some(pt));
        };
        view(w, phone.translation + Vec3::Y * 0.01);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let target = w.resource::<Hands>().held.as_ref().unwrap().entity;
        assert_eq!(w.get::<Object>(target).unwrap().0, "phone");
        view(w, phone.translation + Vec3::new(0.09, 0.01, -0.05));
        for _ in 0..26 {
            app.update();
        }
        let w = app.world_mut();
        let moved = pose(w, "phone");
        assert!(moved.rotation.angle_between(phone.rotation) > 0.1);
        assert!(moved.translation.distance(phone.translation) > 0.06);
        assert_eq!(pose(w, "laptop"), laptop);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyQ);
        app.update();
        let w = app.world_mut();
        assert!(w.resource::<Hands>().held.is_none());
        view(w, laptop.translation + Vec3::Y * 0.08);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let id = w.resource::<Hands>().held.as_ref().unwrap().entity;
        assert_eq!(w.get::<Object>(id).unwrap().0, "laptop");
        view(w, laptop.translation + Vec3::new(-0.15, 0.08, 0.08));
        for _ in 0..5 {
            app.update();
        }
        let w = app.world_mut();
        let shifted = pose(w, "laptop");
        assert!(shifted.translation.distance(laptop.translation) > 0.06);
        assert!(
            w.resource::<Walk>()
                .room
                .display
                .translation
                .distance(shifted.transform_point(Vec3::new(0., 0.137, -0.156)))
                < 1e-4
        );
        w.resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        w.run_system_once(launch).unwrap();
        assert_eq!(w.query::<&Ball>().iter(w).count(), 1);
        for _ in 0..5 {
            app.update();
        }
        crate::preview::snapshot(&mut app, &handle)
            .try_into_dynamic()
            .unwrap()
            .into_rgb8()
            .save("target/preview/objects.png")
            .unwrap();

        // Move two actual pieces of furniture with the same cursor ray.
        for (id, position, yaw, pick, dx) in [
            (
                "chair-a",
                Vec2::new(3.12, 1.58),
                -0.33,
                Vec3::Y * 0.88,
                -0.20,
            ),
            (
                "workbench",
                Vec2::new(-1.48, 1.64),
                0.50,
                Vec3::new(0.65, 0.806, 0.3),
                0.16,
            ),
        ] {
            let w = app.world_mut();
            *w.resource_mut::<Walk>() = Walk {
                position,
                yaw,
                pitch: -0.62,
                hud: false,
                ..default()
            };
            for _ in 0..5 {
                app.update();
            }
            let w = app.world_mut();
            let start = pose(w, id).translation;
            let lamp = pose(w, "lamp").translation;
            view(w, start + pick);
            w.resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            w.run_system_once(drag).unwrap();
            let held = w.resource::<Hands>().held.as_ref().unwrap().entity;
            assert_eq!(w.get::<Object>(held).unwrap().0, id);
            view(w, start + pick + Vec3::X * dx);
            for _ in 0..22 {
                app.update();
            }
            let w = app.world_mut();
            let delta = pose(w, id).translation - start;
            assert!(delta.x * dx.signum() > 0.08, "{id} had delta {delta:?}");
            if id == "workbench" {
                assert!((pose(w, "lamp").translation - lamp).distance(delta) < 0.001);
                assert!(
                    w.resource::<Walk>()
                        .room
                        .lamp
                        .distance(pose(w, "lamp").transform_point(Vec3::new(0., 0.692, -0.177)))
                        < 0.001
                );
            }
            w.resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            app.update();
        }
    }
}
