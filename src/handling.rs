//! Small object sandbox. Held bodies have one kinematic driver. The ball
//! integrates in FixedUpdate, independent of input and render frequency.
use crate::{
    walk::{BACK, HALF_WIDTH, RADIUS, WINDOWS, Walk},
    world::{Body, Mode, Object},
};
use bevy::prelude::*;

mod ball;
pub(crate) mod stand;
pub(crate) use ball::Ball;

#[derive(Resource, Default)]
pub struct Hands {
    pub enabled: bool,
    pub can_recall: bool,
    held: Option<Grip>,
}

struct Grip {
    entity: Entity,
    offset: Vec3,
    spin: f32,
    ball: bool,
    // Keep the last clear landing if the mouse is released over an obstacle.
    landing: Option<(Transform, Option<Entity>)>,
}

impl Hands {
    pub fn holding_ball(&self) -> bool {
        self.held.as_ref().is_some_and(|g| g.ball)
    }
}

pub fn install(app: &mut App) {
    app.init_resource::<Hands>()
        .add_systems(Startup, (stand::spawn, ball::spawn))
        .add_systems(
            Update,
            (toggle, drag)
                .chain()
                .after(crate::input)
                .before(crate::present),
        )
        .add_systems(FixedUpdate, ball::step_ball);
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    (mut hands, walk): (ResMut<Hands>, Res<Walk>),
    window: Single<&Window>,
) {
    if window.focused
        && keys.just_pressed(KeyCode::F2)
        && walk.opening.is_none()
        && walk.focus <= 0.
    {
        hands.enabled = !hands.enabled;
    }
}

// Use the same garden perimeter, two exits and terrace stairs as the walker.
fn open_space(p: Vec2, r: f32) -> bool {
    use crate::{
        garden,
        walk::{DECK, OPENING},
    };
    if p.x.abs() > HALF_WIDTH - r || p.y < DECK + r || p.y > BACK - r {
        return garden::outside_clear(p);
    }
    (p.y - WINDOWS).abs() > r + 0.03 || p.x.abs() < OPENING - r
}

// Endpoints can both be clear on opposite sides of a closed window.
fn within_reach(from: Vec2, to: Vec2, radius: f32) -> bool {
    let count = (from.distance(to) / 0.05).ceil().max(1.) as usize;
    (1..=count).all(|i| open_space(from.lerp(to, i as f32 / count as f32), radius))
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
>;

fn pick(ray: Ray3d, bodies: &Bodies, ball: Entity, center: Vec3) -> Option<Grip> {
    let hit = bodies
        .iter()
        .filter_map(|(id, body, global, parent)| {
            let pose = global.compute_transform();
            let d = body.hit(pose, ray)?;
            Some((d, id, body.mode, pose, parent.map(ChildOf::parent)))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let to = center - ray.origin;
    let along = to.dot(*ray.direction);
    let chord = ball::RADIUS.powi(2) - (to - *ray.direction * along).length_squared();
    if chord >= 0.
        && (0.0..=3.0).contains(&along)
        && hit.is_none_or(|h| along - chord.sqrt() < h.0)
        && within_reach(ray.origin.xz(), center.xz(), ball::RADIUS)
    {
        return Some(Grip {
            entity: ball,
            ball: true,
            offset: Vec3::ZERO,
            spin: 0.,
            landing: None,
        });
    }
    let (d, entity, mode, pose, parent) = hit?;
    (mode != Mode::Fixed && within_reach(ray.origin.xz(), ray.get_point(d).xz(), 0.05)).then_some(
        Grip {
            entity,
            ball: false,
            offset: ray.get_point(d) - pose.translation,
            spin: 0.,
            landing: (mode == Mode::Carry).then_some((pose, parent)),
        },
    )
}

fn free(id: Entity, b: Body, pose: Transform, support: Option<Entity>, bodies: &Bodies) -> bool {
    bodies.iter().all(|(other, shape, g, parent)| {
        other == id
            || parent.is_some_and(|p| p.parent() == id)
            || support == Some(other)
            || !b.overlaps(pose, *shape, g.compute_transform())
    })
}

fn landing(
    id: Entity,
    b: Body,
    rotation: Quat,
    ray: Ray3d,
    offset: Vec3,
    bodies: &Bodies,
    room: &crate::world::Room,
) -> Option<(Transform, Option<Entity>)> {
    let aim = |y: f32| {
        let t = if ray.direction.y < -0.01 {
            (y + offset.y - ray.origin.y) / ray.direction.y
        } else {
            3.
        };
        let mut p = ray.get_point(t.clamp(0.35, 3.)) - offset;
        p.y = y;
        Transform::from_translation(p).with_rotation(rotation)
    };
    let mut best = None;
    let mut top = f32::NEG_INFINITY;
    for (base, other, g, _) in bodies {
        if !other.surface || base == id {
            continue;
        }
        let y = g.translation().y + other.size[1];
        let target = aim(y);
        if y > top && b.fits(target, *other, g.compute_transform()) {
            top = y;
            best = Some((target, Some(base)));
        }
    }
    let (pose, support) = best.unwrap_or_else(|| {
        let mut p = aim(room.floor(ray.origin.xz()));
        p = aim(room.floor(p.translation.xz()));
        p.translation.y = room.floor(p.translation.xz());
        (p, None)
    });
    let r = b.extent(pose, Vec3::X).max(b.extent(pose, Vec3::Z));
    if !open_space(pose.translation.xz(), r)
        || !within_reach(ray.origin.xz(), pose.translation.xz(), r.min(0.18))
        || !free(id, b, pose, support, bodies)
    {
        return None;
    }
    Some((pose, support))
}

#[derive(bevy::ecs::system::SystemParam)]
struct DragInput<'w, 's> {
    window: Single<'w, 's, &'static Window>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    buttons: Res<'w, ButtonInput<MouseButton>>,
    time: Res<'w, Time>,
}

fn drag(
    mut commands: Commands,
    camera: Single<(&Camera, &GlobalTransform), With<Camera3d>>,
    input: DragInput,
    (mut hands, walk): (ResMut<Hands>, Res<Walk>),
    bodies: Bodies,
    mut transforms: Query<&mut Transform, With<Object>>,
    mut ball: Single<(Entity, &mut Ball, &mut Transform), Without<Object>>,
) {
    let DragInput {
        window,
        keys,
        buttons,
        time,
    } = input;
    let (ball_id, physics, bt) = &mut *ball;
    hands.can_recall = window.focused
        && hands.held.is_none()
        && bt.translation.distance_squared(ball::HOME) > 0.001
        && stand::in_sight(&walk);
    if window.focused && keys.just_pressed(KeyCode::F5)
        || hands.can_recall && keys.just_pressed(KeyCode::KeyE)
    {
        **physics = default();
        **bt = ball::home_pose();
        hands.can_recall = false;
    }
    if !hands.enabled
        || !window.focused
        || !buttons.pressed(MouseButton::Left)
        || keys.any_just_pressed([KeyCode::KeyR, KeyCode::F5])
    {
        if let Some(grip) = hands.held.take()
            && let Some((pose, support)) = grip.landing
            && let Ok(mut t) = transforms.get_mut(grip.entity)
        {
            if let Some(base) = support
                && let Ok((_, _, g, _)) = bodies.get(base)
            {
                *t = GlobalTransform::from(pose).reparented_to(g);
                commands.entity(grip.entity).insert(ChildOf(base));
            } else {
                *t = pose;
            }
        }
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
        hands.held = pick(ray, &bodies, *ball_id, bt.translation);
    }
    let Some(grip) = hands.held.as_mut() else {
        return;
    };
    let dt = time.delta_secs().min(1. / 30.);
    let turn = f32::from(keys.pressed(KeyCode::KeyQ)) - f32::from(keys.pressed(KeyCode::KeyE));
    if grip.ball {
        physics.carry(&mut bt.translation, ray.get_point(0.85), dt, &walk.room);
        bt.rotate_y(turn * 2.35 * dt);
        if keys.just_pressed(KeyCode::KeyG) {
            physics.launch(*ray.direction);
            hands.held = None;
        }
        return;
    }
    let Ok((id, b, global, old_parent)) = bodies.get(grip.entity) else {
        hands.held = None;
        return;
    };
    let Ok(mut transform) = transforms.get_mut(id) else {
        return;
    };
    let torque = if b.mode == Mode::Carry { 0.18 } else { 8. };
    let accel = (torque / b.yaw_inertia()).min(50.);
    grip.spin += (turn * 2.35 - grip.spin).clamp(-accel * dt, accel * dt);
    let mut desired = global.compute_transform();
    desired.rotate_y(grip.spin * dt);
    if b.mode == Mode::Carry {
        if old_parent.is_some() {
            commands.entity(id).remove::<ChildOf>();
        }
        if let Some(place) = landing(
            id,
            *b,
            desired.rotation,
            ray,
            grip.offset,
            &bodies,
            &walk.room,
        ) {
            grip.landing = Some(place);
        }
        let mut target = ray.get_point(1.05) - grip.offset;
        target.y = target.y.max(walk.room.floor(target.xz()) + 0.02);
        let towards = desired.translation.lerp(target, 1. - (-17. * dt).exp());
        if within_reach(desired.translation.xz(), towards.xz(), b.half().x.min(0.19)) {
            desired.translation = towards;
        }
        transform.set_if_neq(desired);
        return;
    }
    if ray.direction.y >= -0.01 || !walk.indoors() {
        return;
    }
    let t = (desired.translation.y + grip.offset.y - ray.origin.y) / ray.direction.y;
    let delta = ray.get_point(t) - grip.offset - desired.translation;
    let speed = (8. / b.kg.sqrt()).min(2.5);
    desired.translation += delta.clamp_length_max(speed * dt);
    let pos = desired.translation;
    desired.translation.y = walk.room.floor(pos.xz());
    let dx = b.extent(desired, Vec3::X);
    let dz = b.extent(desired, Vec3::Z);
    if pos.x.abs() + dx > HALF_WIDTH
        || pos.z - dz < WINDOWS
        || pos.z + dz > BACK
        || pos.distance(ray.origin) > 3.2
        || b.blocks(desired, walk.position, RADIUS)
        || !free(id, *b, desired, None, &bodies)
    {
        return;
    }
    transform.set_if_neq(desired);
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
    fn reach_needs_a_door() {
        for x in [0., 2.] {
            assert_eq!(
                within_reach(Vec2::new(x, -1.), Vec2::new(x, -3.), 0.12),
                x == 0.
            );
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
        app.update();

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
                let monitor = pose(w, id).transform_point(Vec3::new(0.005, 1.0285, -0.234));
                assert!(
                    w.resource::<Walk>()
                        .room
                        .ball_parts
                        .iter()
                        .any(|(_, t)| t.translation.distance(monitor) < 0.001)
                );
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

        let frame = |app: &mut App, p: Vec2, yaw, pitch, name: &str| {
            *app.world_mut().resource_mut::<Walk>() = Walk {
                position: p,
                yaw,
                pitch,
                hud: false,
                wind: false,
                ..default()
            };
            for _ in 0..32 {
                app.update();
            }
            let im = crate::preview::snapshot(app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            assert_eq!(im.dimensions(), (5120, 2160));
            im.save(format!("target/preview/{name}.png")).unwrap();
        };
        // The small objects must intercept the ray before the tabletop.
        for key in [
            "planter",
            "vase-c",
            "notebook",
            "notebook-closed",
            "succulent",
            "books",
        ] {
            let w = app.world_mut();
            let at = pose(w, key).translation;
            let ray = Ray3d::new(at + Vec3::Y * 1.25, Dir3::NEG_Y);
            let held = w
                .run_system_once(move |q: Bodies| pick(ray, &q, Entity::PLACEHOLDER, ball::HOME))
                .unwrap()
                .unwrap()
                .entity;
            assert_eq!(w.get::<Object>(held).unwrap().0, key);
        }
        let w = app.world_mut();
        let office = w
            .query::<(Entity, &Object)>()
            .iter(w)
            .find(|(_, id)| id.0 == "office-chair")
            .unwrap()
            .0;
        w.entity_mut(office).insert(
            Transform::from_xyz(-3.29, 0., 1.65).with_rotation(Quat::from_rotation_y(2.84)),
        );
        frame(&mut app, Vec2::new(-1.32, 2.1), 1.36, -0.49, "oak-chair");
        frame(
            &mut app,
            Vec2::new(1.10, -0.46),
            -2.85,
            -0.62,
            "table-props",
        );
        let w = app.world_mut();
        let table = pose(w, "table");
        let at = pose(w, "planter").translation + Vec3::Y * 0.16;
        view(w, at);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let held = w.resource::<Hands>().held.as_ref().unwrap().entity;
        assert_eq!(w.get::<Object>(held).unwrap().0, "planter");
        view(w, Vec3::new(0.75, 0.16, 1.26));
        for _ in 0..14 {
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        let w = app.world_mut();
        assert_eq!(pose(w, "table"), table);
        let landed = pose(w, "planter").translation;
        assert!(landed.x < 1.1 && landed.y.abs() < 0.001, "pot {landed:?}");
        assert!(w.get::<ChildOf>(held).is_none());

        // Re-grab from the floor, walk to another table, and release.
        view(w, landed + Vec3::Y * 0.1);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        let grip = w.resource::<Hands>().held.as_ref().unwrap();
        assert_eq!(grip.entity, held);
        // Keep the grabbed point under the cursor, including the pot's near rim.
        let offset = grip.offset;
        let workbench = pose(w, "workbench");
        let target = workbench.translation + Vec3::new(0.65, 0.806, 0.34);
        *w.resource_mut::<Walk>() = Walk {
            position: Vec2::new(-1.36, 1.67),
            yaw: 0.35,
            pitch: -0.55,
            hud: false,
            ..default()
        };
        for _ in 0..4 {
            app.update();
        }
        view(app.world_mut(), target + offset);
        for _ in 0..18 {
            app.update();
        }
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        app.update();
        let w = app.world_mut();
        let placed = pose(w, "planter").translation;
        let base = w
            .get::<ChildOf>(held)
            .unwrap_or_else(|| panic!("pot at {placed:?}, desk target {target:?}, grip {offset:?}"))
            .parent();
        assert_eq!(w.get::<Object>(base).unwrap().0, "workbench");
        assert_eq!(pose(w, "workbench"), workbench);
        assert!(
            placed.distance(target) < 0.01,
            "pot {placed:?} vs {target:?}"
        );
        frame(&mut app, Vec2::new(2.3, -0.55), -0.98, -0.76, "basketball");
        let w = app.world_mut();
        let entity = w.query_filtered::<Entity, With<Ball>>().single(w).unwrap();
        view(w, ball::HOME);
        w.resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
        w.run_system_once(drag).unwrap();
        assert!(w.resource::<Hands>().holding_ball());
        view(w, Vec3::new(3.55, 1.05, -0.95));
        assert!(w.get::<Window>(win).unwrap().cursor_position().is_some());
        for _ in 0..22 {
            app.update();
        }
        let w = app.world_mut();
        let picked = w.get::<Transform>(entity).unwrap().translation;
        assert!(picked.y > 1., "basketball {picked:?}");
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        w.run_system_once(drag).unwrap();
        assert!(!w.resource::<Hands>().holding_ball());
        assert!(w.get::<Ball>(entity).is_some());
        w.resource_mut::<ButtonInput<MouseButton>>()
            .release(MouseButton::Left);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyG);
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F2);
        w.run_system_once(toggle).unwrap();
        for _ in 0..18 {
            app.update();
        }
        let w = app.world_mut();
        assert_eq!(
            w.query_filtered::<Entity, With<Ball>>().single(w).unwrap(),
            entity
        );
        assert!(
            w.get::<Transform>(entity)
                .unwrap()
                .translation
                .distance(ball::HOME)
                > 0.1
        );
        assert!(w.resource::<Hands>().can_recall);
        let angle = w.resource::<Walk>().yaw;
        w.resource_mut::<Walk>().yaw += std::f32::consts::PI;
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(drag).unwrap();
        assert!(!w.resource::<Hands>().can_recall);
        assert!(
            w.get::<Transform>(entity)
                .unwrap()
                .translation
                .distance(ball::HOME)
                > 0.1
        );
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyE);
        w.resource_mut::<Walk>().yaw = angle;
        let desk = pose(w, "workbench");
        let planter = pose(w, "planter");
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(drag).unwrap();
        assert_eq!(*w.get::<Transform>(entity).unwrap(), ball::home_pose());
        assert!(!w.resource::<Hands>().can_recall);
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyE);
        for _ in 0..12 {
            app.update();
        }
        let w = app.world_mut();
        assert_eq!(pose(w, "workbench"), desk);
        assert_eq!(pose(w, "planter"), planter);
        assert_eq!(*w.get::<Transform>(entity).unwrap(), ball::home_pose());
    }
}
