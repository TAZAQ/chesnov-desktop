//! The contact normal points from the struck body towards the ball.
//! Linear impulses are in world space, torque is about the ceiling anchor.
use super::{Ball, Bodies, Body, Hands, Mode, Motion, Walk, ball, prop_space};
use crate::world::Room;
use bevy::prelude::*;

#[derive(Clone, Copy)]
enum Shape {
    Prop {
        body: Body,
        laptop: bool,
        display: bool,
    },
    Pendant {
        rest: Transform,
        scale: f32,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct Target {
    pub id: Entity,
    pub(crate) pose: Transform,
    shape: Shape,
    velocity: Vec3,
}

const GRAVITY: f32 = 9.81;
const LAMP_MASS: f32 = 2.2;
const PIVOT: f32 = 1.12;
const CENTER: f32 = 0.374;
const RADIUS: f32 = 0.216;
const INERTIA: f32 = LAMP_MASS * ((PIVOT - CENTER) * (PIVOT - CENTER) + 0.4 * RADIUS * RADIUS);

impl Target {
    pub fn prop(id: Entity, body: Body, pose: Transform, laptop: bool) -> Self {
        Self {
            id,
            pose,
            shape: Shape::Prop {
                body,
                laptop,
                display: false,
            },
            velocity: Vec3::ZERO,
        }
    }

    pub fn display(id: Entity, body: Body, pose: Transform) -> Self {
        Self {
            shape: Shape::Prop {
                body,
                laptop: false,
                display: true,
            },
            ..Self::prop(id, body, pose, false)
        }
    }
    pub fn pendant(id: Entity, pose: Transform, rest: Transform, scale: f32) -> Self {
        Self {
            id,
            pose,
            shape: Shape::Pendant { rest, scale },
            velocity: Vec3::ZERO,
        }
    }

    pub(super) fn contact(&self, p: Vec3) -> Option<(Vec3, f32)> {
        let frame = self.pose;
        match self.shape {
            Shape::Prop { display: true, .. } => {
                let mut hit = ball::overlap(
                    p,
                    Body::fixed([0.378, 0.026, 0.228]),
                    frame * Transform::from_xyz(0., 0., -0.012),
                )
                .or_else(|| {
                    ball::overlap(
                        p,
                        Body::fixed([0.058, 0.389, 0.058]),
                        frame * Transform::from_xyz(0., 0.026, -0.074),
                    )
                });
                for i in -2..=2 {
                    let x = i as f32 * 0.162;
                    let slice = frame
                        * Transform::from_xyz(x, 0.214, x * x / 3.6 - 0.024)
                            .with_rotation(Quat::from_rotation_y(-x / 1.8));
                    if let Some(contact) =
                        ball::overlap(p, Body::fixed([0.165, 0.364, 0.044]), slice)
                        && hit.is_none_or(|h| h.1 < contact.1)
                    {
                        hit = Some(contact);
                    }
                }
                hit
            }
            Shape::Prop {
                body,
                laptop: false,
                ..
            } => ball::overlap(p, body, frame),
            Shape::Prop { laptop: true, .. } => {
                let base = ball::overlap(p, Body::fixed([0.382, 0.021, 0.261]), frame);
                let lid = frame
                    * Transform::from_xyz(0., 0.018, -0.128)
                        .with_rotation(Quat::from_rotation_x(-0.278));
                let screen = ball::overlap(p, Body::fixed([0.382, 0.242, 0.012]), lid);
                match (base, screen) {
                    (Some(a), Some(b)) => Some(if a.1 > b.1 { a } else { b }),
                    _ => base.or(screen),
                }
            }
            Shape::Pendant { scale, .. } => {
                // Truncated spherical shade with a metal neck and a thin suspension.
                let local = frame.rotation.inverse() * (p - frame.translation) / scale;
                let v = local - Vec3::Y * CENTER;
                let mut closest = v.clamp_length_max(RADIUS);
                if closest.y < 0.221 - CENTER {
                    closest.y = 0.221 - CENTER;
                    let edge = v.xz().clamp_length_max(0.153);
                    closest.x = edge.x;
                    closest.z = edge.y;
                }
                let glass = v - closest;
                let wire = local - Vec3::Y * local.y.clamp(0.58, PIVOT);
                let d = if wire.length() - 0.007 < glass.length() {
                    wire - wire.clamp_length_max(0.007)
                } else {
                    glass
                };
                let depth = ball::RADIUS - d.length() * scale;
                (depth > 0.).then(|| (frame.rotation * d.normalize_or(Vec3::NEG_Y), depth))
            }
        }
    }

    // Contact speed and inverse effective mass along the normal. A support
    // resists the downward impulse of a ball landing on a resting object.
    pub(super) fn response(&self, point: Vec3, n: Vec3) -> (f32, f32) {
        match self.shape {
            Shape::Prop { body, .. } => {
                let inv = if n.y > 0. && self.velocity.y == 0. {
                    n.xz().length_squared()
                } else {
                    1.
                };
                (self.velocity.dot(n), inv / body.kg)
            }
            Shape::Pendant { rest, scale } => {
                let arm = point - rest.transform_point(Vec3::Y * (PIVOT * scale));
                let axis = arm
                    .cross(n)
                    .reject_from_normalized(self.pose.rotation * Vec3::Y);
                (
                    self.velocity.dot(axis),
                    axis.length_squared() / (INERTIA * scale * scale),
                )
            }
        }
    }

    pub(super) fn push(&mut self, point: Vec3, mut impulse: Vec3) {
        match self.shape {
            Shape::Prop { body, .. } => {
                if self.velocity.y == 0. {
                    impulse.y = impulse.y.max(0.)
                }
                self.velocity += impulse / body.kg;
            }
            Shape::Pendant { rest, scale } => {
                let arm = point - rest.transform_point(Vec3::Y * (PIVOT * scale));
                self.velocity += arm
                    .cross(impulse)
                    .reject_from_normalized(self.pose.rotation * Vec3::Y)
                    / (INERTIA * scale * scale);
            }
        }
    }

    fn swing(&mut self, rest: Transform, scale: f32, h: f32) {
        let anchor = rest.transform_point(Vec3::Y * (PIVOT * scale));
        let up = self.pose.rotation * Vec3::Y;
        let gravity =
            up.cross(Vec3::Y) * (GRAVITY * LAMP_MASS * (PIVOT - CENTER) / (INERTIA * scale));
        self.velocity = (self.velocity + gravity * h) * (-0.86 * h).exp();
        let direction = Quat::from_scaled_axis(self.velocity * h) * up;
        self.pose.rotation = Quat::from_rotation_arc(Vec3::Y, direction) * rest.rotation;
        self.pose.translation = anchor - self.pose.rotation * (Vec3::Y * (PIVOT * scale));
        if self.velocity.length_squared() < 1e-5 && direction.distance_squared(Vec3::Y) < 1e-6 {
            self.pose = rest;
            self.velocity = Vec3::ZERO;
        }
    }
}

// Only small loose objects can slide. Use the same oriented footprints as
// placement, with substeps for the lightest objects and thin obstructions.
fn advance(i: usize, h: f32, room: &mut Room, bodies: &Bodies) -> Option<(Entity, Transform)> {
    let a = room.targets[i];
    let Shape::Prop { body, .. } = a.shape else {
        return None;
    };
    let mut pose = a.pose;
    let mut velocity = a.velocity;
    let old = pose.translation;
    let mut pos = old + velocity * h;
    let mut support = None;
    let mut top = room.floor(pos.xz());
    let mut soft = false;
    let mut polished = false;
    let mut overhang = Vec3::ZERO;
    for (id, b, g, _) in bodies {
        let b = &room.face(id, *b);
        if !b.surface || id == a.id || super::carried_by(id, a.id, bodies) {
            continue;
        }
        let base = g.compute_transform();
        let center = (base.rotation.inverse() * (pos - base.translation)).xz();
        // A projected box test alone leaves false contacts at rotated corners.
        let projected = Transform {
            translation: pos.with_y(base.translation.y + b.gap),
            ..pose
        };
        if !body.overlaps(projected, *b, base) {
            continue;
        }
        let at = Transform {
            translation: pos,
            ..pose
        };
        let y = room.top(*b, base, body, at);
        let cloth = room.bedding(base).is_some();
        if y >= top
            && (old.y + 0.006 >= y || (cloth && old.y >= base.translation.y + b.size[1] - 0.006))
        {
            top = y;
            support = Some((id, base));
            soft = cloth;
            polished = room.polished == Some(id);
            let mass =
                center + (base.rotation.inverse() * pose.rotation * room.center_of_mass(a.id)).xz();
            let beyond = b.overhang(mass);
            overhang = base.rotation * Vec3::new(beyond.x, 0., beyond.y);
        }
    }
    // Never freeze at the height of the last valid hand pose over the
    // terrace rail. Let gravity carry the object down one of its sides.
    for &(rail, base) in &room.ball_parts {
        if rail.size[1] != 1.79 {
            continue;
        }
        let local = (base.rotation.inverse() * (pos - base.translation)).xz();
        let span = 2. * rail.half().xz() - body.limits(pose, rail, base);
        if local.abs().cmplt(span).all() {
            let axis = if span.x < span.y {
                Vec3::X * local.x.signum()
            } else {
                Vec3::Z * local.y.signum()
            };
            let cap = base.translation.y + rail.size[1];
            if old.y >= cap - 0.002 && cap >= top {
                top = cap;
                overhang = axis;
                support = None;
            } else if old.y < cap {
                let d = if span.x < span.y {
                    span.x - local.x.abs()
                } else {
                    span.y - local.y.abs()
                };
                pos += axis * (d + 0.002);
            }
        }
    }
    velocity.y -= GRAVITY * h;
    pos.y = (old.y + velocity.y * h).max(top);
    if pos.y <= top {
        let normal_speed = (-velocity.y).max(0.);
        velocity.y = 0.;
        // Upright props slide clear once their centre of mass passes the edge.
        let friction = if overhang != Vec3::ZERO {
            velocity += overhang.normalize_or_zero() * (GRAVITY * h * 0.45);
            0.
        } else if polished {
            0.063 // smooth lacquer once static friction is broken
        } else if soft {
            0.92
        } else {
            0.18
        };
        let v = velocity.xz();
        let new = v - v.clamp_length_max(friction * normal_speed);
        velocity = Vec3::new(new.x, 0., new.y);
    }
    pose.translation = pos;
    let blocked = !prop_space(pos.xz(), body.half().xz().max_element())
        || bodies.iter().any(|(id, b, g, _)| {
            b.mode != Mode::Carry
                && !super::carried_by(id, a.id, bodies)
                && !support.is_some_and(|(base, _)| base == id)
                && body.overlaps(pose, *b, g.compute_transform())
        })
        || room
            .desk_parts
            .iter()
            .chain(&room.ball_parts)
            .any(|&(b, t)| body.overlaps(pose, b, t));
    if blocked {
        // A sideways hit against a wall must not cancel an ongoing fall.
        pose.translation = old;
        velocity = if pos.xz() != old.xz() && old.y > top + 0.001 {
            Vec3::Y * velocity.y.min(-0.001)
        } else {
            Vec3::ZERO
        };
    } else {
        for j in 0..room.targets.len() {
            let other = room.targets[j];
            if i == j
                || support.is_some_and(|(id, _)| id == other.id)
                || super::carried_by(other.id, a.id, bodies)
            {
                continue;
            }
            let Shape::Prop { body: shape, .. } = other.shape else {
                continue;
            };
            if !body.overlaps(pose, shape, other.pose) {
                continue;
            }
            let other_top = other.pose.translation.y + shape.size[1];
            if old.y >= other_top - 0.001 && velocity.y < 0. {
                pose.translation.y = other_top;
                velocity.y = 0.;
                break;
            }
            let n = (other.pose.translation - old)
                .with_y(0.)
                .normalize_or_zero();
            let speed = (velocity - other.velocity).dot(n);
            if speed > 0. {
                let jn = 1.15 * speed / (body.kg.recip() + shape.kg.recip());
                velocity -= n * (jn / body.kg);
                room.targets[j].velocity += n * (jn / shape.kg);
            }
            pose.translation = old;
            break;
        }
    }
    room.targets[i].pose = pose;
    room.targets[i].velocity = velocity;
    // Keep falling and sliding objects in world space until contact settles.
    support.filter(|_| velocity == Vec3::ZERO && (pose.translation.y - top).abs() < 0.001)
}

pub(super) fn pin_mount(
    walk: Res<Walk>,
    mut mounts: Query<&mut Transform, With<crate::silhouette::CeilingCup>>,
) {
    for target in &walk.room.targets {
        if let Shape::Pendant { rest, .. } = target.shape {
            let rotation = target.pose.rotation.inverse() * rest.rotation;
            let anchor = Vec3::Y * PIVOT;
            for mut t in &mut mounts {
                t.set_if_neq(
                    Transform::from_rotation(rotation).with_translation(anchor - rotation * anchor),
                );
            }
        }
    }
}

type Movers<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Transform,
        Option<&'static Motion>,
        Option<&'static ChildOf>,
    ),
    With<super::Object>,
>;

pub(super) fn simulate(
    mut commands: Commands,
    time: Res<Time<Fixed>>,
    mut walk: ResMut<Walk>,
    hands: Res<Hands>,
    bodies: Bodies,
    mut objects: Movers,
    mut ball: Single<(&mut Ball, &mut Transform), Without<super::Object>>,
) {
    let room = &mut walk.bypass_change_detection().room;
    let dt = time.delta_secs();
    let (b, t) = &mut *ball;
    let mut next = **t;
    for target in &mut room.targets {
        target.velocity = objects
            .get(target.id)
            .ok()
            .and_then(|(_, m, _)| m)
            .map_or(Vec3::ZERO, |m| m.0);
    }
    if !hands.holding_ball() {
        b.step(&mut next, dt, room);
    }
    for i in 0..room.targets.len() {
        let target = room.targets[i];
        let id = target.id;
        let Ok((mut transform, active, parent)) = objects.get_mut(id) else {
            continue;
        };
        if hands.held.as_ref().is_some_and(|h| h.entity == id)
            || active.is_none() && target.velocity == Vec3::ZERO
        {
            continue;
        }
        let mut support = None;
        match target.shape {
            Shape::Pendant { rest, scale } => room.targets[i].swing(rest, scale, dt),
            Shape::Prop { .. } => {
                let steps = (target.velocity.length() * dt / 0.023)
                    .ceil()
                    .clamp(1., 24.) as usize;
                for _ in 0..steps {
                    let y = room.targets[i].pose.translation.y;
                    support = advance(i, dt / steps as f32, room, &bodies);
                    if !hands.holding_ball()
                        && room.targets[i].pose.translation.y < y
                        && b.under_base(next.translation, &mut room.targets[i])
                    {
                        room.targets[i].velocity.y = -0.001;
                        break;
                    }
                }
            }
        }
        let final_body = room.targets[i];
        let mut local = final_body.pose;
        if let Some((base, frame)) = support {
            local = GlobalTransform::from(local).reparented_to(&GlobalTransform::from(frame));
            if parent.map(ChildOf::parent) != Some(base) {
                commands.entity(id).insert(ChildOf(base));
            }
        } else if parent.is_some() {
            commands.entity(id).remove::<ChildOf>();
        }
        transform.set_if_neq(local);
    }
    // A later contact can wake a prop that has already had its turn.
    for target in &room.targets {
        if hands.held.as_ref().is_some_and(|h| h.entity == target.id) {
            continue;
        }
        let Ok((_, active, _)) = objects.get(target.id) else {
            continue;
        };
        if target.velocity != Vec3::ZERO {
            commands.entity(target.id).insert(Motion(target.velocity));
        } else if active.is_some() {
            commands.entity(target.id).remove::<Motion>();
        }
    }
    t.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn mass_and_normal_control_recoil() {
        let mut results = vec![];
        for kg in [0.184, 1.72, 8.4] {
            let item = Body {
                mode: Mode::Carry,
                kg,
                ..Body::fixed([0.3, 0.3, 0.3])
            };
            let mut t = Target::prop(Entity::PLACEHOLDER, item, Transform::IDENTITY, false);
            let mut ball = Ball::default();
            ball.velocity = Vec3::NEG_X * 5.;
            let mut p = Vec3::new(0.26, 0.15, 0.);
            ball.impact(&mut p, &mut t);
            assert!((ball::MASS * (ball.velocity.x + 5.) + kg * t.velocity.x).abs() < 1e-5);
            assert!(t.velocity.x < 0.);
            results.push(-t.velocity.x);
        }
        assert!(results[0] > results[1] && results[1] > results[2]);
    }

    #[test]
    fn bed_is_soft_except_for_the_headboard() {
        let mut room = Room::initial();
        let bed = room.bed;
        let mut t = bed * Transform::from_xyz(0.02, 1.47, -0.65);
        let mut b = Ball::default();
        let mut bounce = 0_f32;
        for _ in 0..192 {
            b.step(&mut t, 1. / 64., &mut room);
            bounce = bounce.max(b.velocity.y);
        }
        assert!((0.72..0.83).contains(&t.translation.y), "{t:?}");
        assert!((0.4..1.35).contains(&bounce) && b.velocity == Vec3::ZERO);
        t = bed * Transform::from_xyz(0., 1.02, 0.4);
        b.velocity = Vec3::Z * 5.;
        for _ in 0..8 {
            b.step(&mut t, 1. / 64., &mut room)
        }
        assert!(b.velocity.z < 0.);
    }

    #[test]
    fn basketball_rests_on_library_and_kitchen_tables() {
        let mut room = Room::initial();
        for (x, top, z) in [(5.12, 0.59, 7.53), (-14.94, -1.28, -4.21)] {
            let mut t = Transform::from_xyz(x, top + 0.39, z);
            let mut b = Ball::default();
            for _ in 0..192 {
                b.step(&mut t, 1. / 64., &mut room);
            }
            assert!(
                (t.translation.y - top - ball::RADIUS).abs() < 0.001,
                "{t:?}"
            );
            assert_eq!(b.velocity, Vec3::ZERO);
        }
    }

    #[test]
    fn lifting_a_laptop_sweeps_the_ball_on_the_deck() {
        let room = Room::initial();
        let mut laptop = *room
            .targets
            .iter()
            .find(|t| matches!(t.shape, Shape::Prop { laptop: true, .. }))
            .unwrap();
        laptop.pose = Transform::from_xyz(0., 0., -4.);
        let mut p = laptop.pose.translation + Vec3::Y * (0.021 + ball::RADIUS);
        let mut ball = Ball::default();
        let end = Transform::from_xyz(0., 0.65, -4.);
        ball.sweep(&mut p, &mut laptop, end, 1. / 60., &room);
        assert!(
            p.y >= 0.65 + 0.021 + ball::RADIUS - 0.0001 && ball.velocity.y > 0.,
            "{p:?}"
        );
    }

    #[test]
    fn lowering_a_laptop_cannot_press_a_ball_through_the_deck() {
        let room = Room::initial();
        let mut laptop = *room
            .targets
            .iter()
            .find(|t| matches!(t.shape, Shape::Prop { laptop: true, .. }))
            .unwrap();
        laptop.pose = Transform::from_xyz(0., 0.6, -4.);
        let mut p = Vec3::new(0., ball::RADIUS, -4.);
        let mut ball = Ball::default();
        ball.sweep(
            &mut p,
            &mut laptop,
            Transform::from_xyz(0., 0.045, -4.),
            1. / 60.,
            &room,
        );
        assert!(p.y >= ball::RADIUS && laptop.pose.translation.y >= p.y + ball::RADIUS);
        assert!(ball.velocity.xz().length() > 0.);
    }

    #[test]
    fn shade_transfers_impulse_then_settles_at_the_socket() {
        let mut room = Room::initial();
        let t = room
            .targets
            .iter_mut()
            .find(|t| matches!(t.shape, Shape::Pendant { .. }))
            .unwrap();
        let Shape::Pendant { rest, scale } = t.shape else {
            unreachable!()
        };
        let mut p = rest.translation
            + Vec3::Y * CENTER * scale
            + Vec3::Z * (RADIUS * scale + ball::RADIUS - 0.01);
        let mut ball = Ball::default();
        ball.velocity = Vec3::NEG_Z * 5.;
        ball.impact(&mut p, t);
        assert!(ball.velocity.z > 0.);
        let mut peak = 0_f32;
        for _ in 0..1300 {
            t.swing(rest, scale, 1. / 64.);
            let anchor = Vec3::Y * (PIVOT * scale);
            assert!(
                t.pose
                    .transform_point(anchor)
                    .distance(rest.transform_point(anchor))
                    < 1e-5
            );
            peak = peak.max(t.pose.translation.distance(rest.translation));
        }
        assert!(peak > 0.17 && peak < 1. && t.pose == rest);
    }

    #[test]
    #[ignore = "render live contacts and the pendant shadow at native resolution"]
    fn check_contacts() {
        use super::super::{Grip, drag};
        use crate::{walk::Light, world::Object};
        use bevy::time::TimeUpdateStrategy;
        use std::time::Duration;
        let (mut app, handle) = crate::preview::loaded_offscreen();
        let tick = Duration::from_secs_f64(1. / 64.);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
        let win = app
            .world_mut()
            .spawn(Window {
                focused: true,
                resolution: (5120, 2160).into(),
                ..default()
            })
            .id();
        let id = |w: &mut World, key: &str| {
            w.query::<(Entity, &Object)>()
                .iter(w)
                .find(|(_, o)| o.0 == key)
                .unwrap()
                .0
        };
        let pose = |app: &App, e| {
            app.world()
                .get::<GlobalTransform>(e)
                .unwrap()
                .compute_transform()
        };
        let ball = app
            .world_mut()
            .query_filtered::<Entity, With<Ball>>()
            .single(app.world())
            .unwrap();
        let aim = |app: &mut App, p: Vec2, yaw, pitch, light| {
            {
                let mut walk = app.world_mut().resource_mut::<Walk>();
                walk.position = p;
                walk.yaw = yaw;
                walk.pitch = pitch;
                walk.hud = false;
                walk.wind = false;
                walk.light = light;
            }
            for _ in 0..15 {
                app.update();
            }
        };
        let shot = |app: &mut App, name: &str| {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
            for _ in 0..8 {
                app.update();
            }
            let im = crate::preview::snapshot(app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            assert_eq!(im.dimensions(), (5120, 2160));
            im.save(format!("target/preview/{name}.png")).unwrap();
            app.insert_resource(TimeUpdateStrategy::ManualDuration(tick));
        };
        let throw = |app: &mut App, at: Vec3, v: Vec3| {
            let mut b = Ball::default();
            b.velocity = v;
            app.world_mut()
                .entity_mut(ball)
                .insert((b, Transform::from_translation(at)));
        };
        let laptop = id(app.world_mut(), "laptop");
        let chair = id(app.world_mut(), "chair-b");
        let lamp = id(app.world_mut(), "pendant");
        let rest = pose(&app, lamp);
        let mount = app
            .world_mut()
            .query_filtered::<Entity, With<crate::silhouette::CeilingCup>>()
            .single(app.world())
            .unwrap();
        let ceiling = pose(&app, mount);
        let socket = Vec3::Y * (PIVOT * 1.165);
        let center = Vec3::Y * 0.435;
        let light = app
            .world_mut()
            .query::<(Entity, &ChildOf, &PointLight)>()
            .iter(app.world())
            .find(|(_, p, _)| p.parent() == lamp)
            .unwrap()
            .0;
        aim(&mut app, Vec2::new(-0.75, 1.02), -1.63, 0.015, Light::Dusk);
        let lamp_pos = pose(&app, light).translation;
        assert!(lamp_pos.distance(rest.transform_point(center)) < 0.001);
        assert!(
            app.world()
                .get::<PointLight>(light)
                .unwrap()
                .shadow_maps_enabled
        );
        shot(&mut app, "pendant-still");
        throw(
            &mut app,
            lamp_pos + Vec3::new(-0.10, -0.13, 0.86),
            Vec3::new(0., 1.4, -5.7),
        );
        for _ in 0..29 {
            app.update();
        }
        let tilted = pose(&app, lamp);
        let now = pose(&app, light).translation;
        println!("light moved {:.3} m", lamp_pos.distance(now));
        assert!(lamp_pos.distance(now) > 0.14);
        assert!(
            tilted
                .transform_point(socket)
                .distance(rest.transform_point(socket))
                < 0.001
        );
        assert!(now.distance(tilted.transform_point(center)) < 0.001);
        let fixed_mount = pose(&app, mount);
        assert!(fixed_mount.rotation.angle_between(ceiling.rotation) < 0.001);
        assert!(fixed_mount.translation.distance(ceiling.translation) < 0.001);
        shot(&mut app, "pendant-moving");

        throw(&mut app, ball::HOME, Vec3::ZERO);
        aim(&mut app, Vec2::new(2.94, 1.95), 1.08, -0.79, Light::Day);
        let before = pose(&app, laptop);
        let fixed = pose(&app, chair);
        let front = before.rotation * Vec3::Z;
        throw(
            &mut app,
            before.translation + front * 0.42 + Vec3::Y * 0.195,
            -front * 5.7,
        );
        for _ in 0..11 {
            app.update();
        }
        let delta = pose(&app, laptop).translation - before.translation;
        println!("laptop displacement {delta:?}");
        assert!(delta.dot(-front) > 0.045);
        assert!(app.world().get::<Ball>(ball).unwrap().velocity.dot(front) > 0.);
        assert_eq!(fixed, pose(&app, chair));
        throw(&mut app, ball::HOME, Vec3::ZERO);
        let mut fell = false;
        for _ in 0..186 {
            app.update();
            let at = pose(&app, laptop).translation;
            fell |= at.y > 0.04 && at.y < 0.44;
            if app.world().get::<Motion>(laptop).is_none() {
                break;
            }
        }
        let after = pose(&app, laptop);
        println!(
            "after slide {:?} velocity {:?}",
            after.translation,
            app.world().get::<Motion>(laptop).map(|m| m.0)
        );
        assert!(app.world().get::<Motion>(laptop).is_none());
        assert!(fell && after.translation.y < 0.03 && app.world().get::<ChildOf>(laptop).is_none());
        let release = |app: &mut App, item: Entity, at: Vec3| {
            let w = app.world_mut();
            let (camera, t) = w
                .query_filtered::<(&Camera, &GlobalTransform), With<IsDefaultUiCamera>>()
                .single(w)
                .unwrap();
            let cursor = camera.world_to_viewport(t, at).unwrap();
            w.get_mut::<Window>(win)
                .unwrap()
                .set_cursor_position(Some(cursor));
            let mut input = w.resource_mut::<ButtonInput<MouseButton>>();
            input.press(MouseButton::Left);
            input.clear();
            let mut hands = w.resource_mut::<Hands>();
            hands.enabled = true;
            hands.held = Some(Grip {
                entity: item,
                offset: Vec3::ZERO,
                turn_left: 0.,
                ball: false,
                support: None,
            });
            w.run_system_once(drag).unwrap();
            assert!(
                w.resource::<Hands>()
                    .held
                    .as_ref()
                    .unwrap()
                    .support
                    .is_some(),
                "no support at {at:?}"
            );
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .release(MouseButton::Left);
            app.update();
            for _ in 0..38 {
                app.update();
            }
            assert!(app.world().get::<Motion>(item).is_none());
            let landed = pose(app, item).translation;
            println!("release {at:?} landed at {landed:?}");
            assert!(landed.xz().distance(at.xz()) < 0.26);
            landed
        };

        let plant = id(app.world_mut(), "planter");
        let phone = id(app.world_mut(), "phone");
        // The tall shelf has an encyclopedia set between its two free ends.
        let shelf = Vec2::new(-3.04, 2.82);
        aim(
            &mut app,
            shelf,
            std::f32::consts::FRAC_PI_2,
            0.39,
            Light::Day,
        );
        let top = release(&mut app, plant, Vec3::new(-4.26, 2.04, 3.35));
        assert!((top.y - 2.0715).abs() < 0.001);
        let upper = release(&mut app, phone, Vec3::new(-4.26, 2.04, 2.29));
        assert!((upper.y - top.y).abs() < 0.001);
        let ray = Ray3d::new(
            Vec3::new(shelf.x, 1.55, upper.z),
            Dir3::new(Vec3::new(-1.22, 0.49, 0.)).unwrap(),
        );
        let grab = app
            .world_mut()
            .run_system_once(move |q: Bodies| {
                super::super::pick(ray, &q, Entity::PLACEHOLDER, ball::HOME)
            })
            .unwrap()
            .unwrap();
        assert_eq!(grab.entity, phone);
        shot(&mut app, "wall-shelf");
        aim(&mut app, Vec2::new(8.17, -3.50), 0., -0.72, Light::Day);
        let bench = release(&mut app, phone, Vec3::new(8.17, 0.46, -4.655));
        assert!((bench.y - 0.46).abs() < 0.001);
        shot(&mut app, "foyer-phone");
        // Aim at the clear worktop above the dishwasher, between sink and hob.
        aim(
            &mut app,
            Vec2::new(-16.05, -6.12),
            std::f32::consts::FRAC_PI_2,
            -0.52,
            Light::Day,
        );
        let counter = release(&mut app, phone, Vec3::new(-17.28, -1.12, -6.12));
        assert!((counter.y - (-2.04 + 0.92)).abs() < 0.001);
        let board = app.world().get::<ChildOf>(phone).unwrap().parent();
        let kitchen = id(app.world_mut(), "kitchen");
        assert_eq!(app.world().get::<ChildOf>(board).unwrap().parent(), kitchen);
        shot(&mut app, "kitchen-counter");
        aim(&mut app, Vec2::new(-1.815, 6.24), 2.08, -0.47, Light::Day);
        let linen = release(&mut app, laptop, Vec3::new(-3.055, 0.655, 6.55));
        assert!((0.62..0.74).contains(&linen.y));
        throw(&mut app, Vec3::new(-3.435, 1.38, 7.34), Vec3::ZERO);
        for _ in 0..80 {
            app.update();
        }
        assert!((0.68..0.9).contains(&pose(&app, ball).translation.y));
        shot(&mut app, "basketball-on-bed");
    }
}
