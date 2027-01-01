//! The basketball is one persistent entity. Picking it up suspends the
//! fixed-step integrator until release, including a walk through the terrace.
use super::{impact::Target, stand};
use crate::{
    garden,
    world::{Body, Room},
};
use bevy::{
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub(crate) const RADIUS: f32 = 0.12;
pub(super) const MASS: f32 = 0.62;
pub(super) const HOME: Vec3 = Vec3::new(
    stand::BASE.1.translation.x,
    stand::BASE.0.size[1] + RADIUS,
    stand::BASE.1.translation.z,
);

pub(super) fn home_pose() -> Transform {
    Transform::from_translation(HOME).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        -0.83,
        -0.48,
        0.44,
    ))
}

#[derive(Component, Default)]
pub(crate) struct Ball {
    pub(super) velocity: Vec3,
    spin: Vec3,
}

// Draw the channels on the unit sphere, so the two curved seams join
// across the UV wrap. The pebble grain is fixed in the leather as it rolls.
fn leather() -> Image {
    const W: u32 = 1024;
    const H: u32 = W / 2;
    let mut pixels = Vec::with_capacity((W * H * 4) as usize);
    let mut seed = 43_u32;
    for row in 0..H {
        let v = (row as f32 + 0.5) / H as f32;
        let ring = (v * std::f32::consts::PI).sin();
        for col in 0..W {
            let u = (col as f32 + 0.5) / W as f32;
            let (s, c) = (u * std::f32::consts::TAU).sin_cos();
            let (x, y) = ((c * ring).abs(), (s * ring).abs());
            let arc = (x - 0.36 - 0.74 * y * y).abs() / (1. + 2.19 * y * y).sqrt();
            let d = x.min(y).min(arc);
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (seed >> 24) as f32 / 255. - 0.5;
            let b = v * 128.;
            let a = u * (256. * ring).round() + (b.floor() % 2.) * 0.5;
            let r = Vec2::new(a.fract() - 0.5, b.fract() - 0.5).length();
            let grain = (0.50 - r + 0.12 * noise).clamp(0., 0.22);
            let leather = Vec3::new(209., 88., 32.) * (0.88 + grain + 0.11 * noise + 0.05 * y);
            let seam = Vec3::new(31., 25., 23.) * (1. + noise * 0.16);
            let rgb = seam.lerp(leather, ((d - 0.017) * 150.).clamp(0., 1.));
            pixels.extend_from_slice(&[rgb.x as u8, rgb.y as u8, rgb.z as u8, 255]);
        }
    }
    Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

pub(super) fn spawn(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Basketball"),
        Ball::default(),
        home_pose(),
        Mesh3d(meshes.add(Sphere::new(RADIUS).mesh().uv(80, 48))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color_texture: Some(images.add(leather())),
            perceptual_roughness: 0.61,
            ..default()
        })),
    ));
}

impl Ball {
    pub(super) fn launch(&mut self, dir: Vec3) {
        let impulse = dir * 3.65 + Vec3::Y * 1.14;
        self.velocity = impulse / MASS;
        self.spin = (Vec3::Y * 0.018).cross(impulse) / (2. / 3. * MASS * RADIUS.powi(2));
    }

    fn contact(&mut self, pos: &mut Vec3, n: Vec3, depth: f32, bounce: f32) {
        if depth <= 0. {
            return;
        }
        *pos += n * depth;
        let speed = self.velocity.dot(n);
        if speed >= 0. {
            return;
        }
        let tangent = self.velocity - n * speed;
        let rebound = if speed < -0.43 { bounce } else { 0. };
        self.velocity = tangent * (if bounce < 0.6 { 0.91 } else { 0.975 }) - speed * n * rebound;
        self.spin = self.spin.lerp(n.cross(tangent) / RADIUS, 0.24);
    }

    pub(super) fn carry(&mut self, p: &mut Vec3, target: Vec3, dt: f32, room: &Room) {
        *self = default();
        let delta = (target - *p).clamp_length_max(9. * dt);
        // Keep close-range throws on the near side of a screen, even if
        // the cursor would otherwise place the held ball behind it.
        let steps = (delta.length() / (RADIUS * 0.42)).ceil().max(1.) as usize;
        for _ in 0..steps {
            self.displace(p, delta / steps as f32, room);
            for prop in &room.targets {
                if let Some((n, depth)) = prop.contact(*p) {
                    *p += n * depth;
                }
            }
        }
    }

    pub(super) fn step(&mut self, t: &mut Transform, dt: f32, room: &mut Room) {
        // A returned ball rests on a fixed mount until picked up.
        if t.translation == HOME && self.velocity == Vec3::ZERO && self.spin == Vec3::ZERO {
            return;
        }
        let steps = ((self.velocity.length() * dt / (RADIUS * 0.42)).ceil() as usize).clamp(1, 12);
        let h = dt / steps as f32;
        let p = &mut t.translation;
        for _ in 0..steps {
            self.velocity.y -= 9.81 * h;
            self.displace(p, self.velocity * h, room);
            for target in &mut room.targets {
                self.impact(p, target);
            }
            t.rotation = (Quat::from_scaled_axis(self.spin * h) * t.rotation).normalize();
        }
        if self.velocity.length_squared() < 0.0004 && self.spin.length_squared() < 0.1 {
            *self = default();
        }
    }

    fn displace(&mut self, p: &mut Vec3, delta: Vec3, room: &Room) {
        let prev = *p;
        // A high throw hits the lintel from the side before entering a room.
        let clear = |at| {
            garden::object_clear(at, RADIUS)
                && prev.y + RADIUS <= garden::ceiling(at, RADIUS) + 0.001
        };
        *p += delta;
        if !clear(p.xz()) {
            if !clear(Vec2::new(p.x, prev.z)) {
                p.x = prev.x;
                self.velocity.x *= -0.69;
            }
            if !clear(p.xz()) {
                p.z = prev.z;
                self.velocity.z *= -0.69;
            }
        }
        let floor = room.floor(p.xz());
        let bounce = if garden::soft_ground(p.xz()) {
            0.41
        } else {
            0.79
        };
        self.contact(p, Vec3::Y, floor + RADIUS - p.y, bounce);
        let ceiling = garden::ceiling(p.xz(), RADIUS);
        self.contact(p, Vec3::NEG_Y, p.y + RADIUS - ceiling, 0.7);
        for &(body, base) in room
            .solids
            .iter()
            .chain(&room.ball_parts)
            .chain(&room.desk_parts)
        {
            let soft = body.surface
                && (room.bedding(base).is_some()
                    || room.seats.iter().any(|s| s.is_lounge_at(base.translation)));
            let mut shape = body;
            if soft
                && p.xz().distance_squared(base.translation.xz())
                    < (body.half().length() + RADIUS).powi(2)
            {
                let patch = Body {
                    round: true,
                    ..Body::fixed([0.11, 0.12, 0.11])
                };
                shape.size[1] = room.top(body, base, patch, Transform::from_translation(*p))
                    - base.translation.y;
            }
            if let Some((n, depth)) = overlap(*p, shape, base) {
                self.contact(p, n, depth, if soft { 0.24 } else { 0.74 });
            }
        }
    }

    pub(super) fn impact(&mut self, p: &mut Vec3, target: &mut Target) {
        let Some((n, depth)) = target.contact(*p) else {
            return;
        };
        *p += n * depth;
        let point = *p - n * RADIUS;
        let (speed, inverse_mass) = target.response(point, n);
        let closing = speed - self.velocity.dot(n);
        if closing <= 0. {
            return;
        }
        let restitution = if closing > 0.43 { 0.62 } else { 0. };
        let j = (1. + restitution) * closing / (MASS.recip() + inverse_mass);
        self.velocity += n * (j / MASS);
        target.push(point, -n * j);
        let along = self.velocity - n * self.velocity.dot(n);
        self.velocity -= along * 0.025;
        self.spin = self.spin.lerp(n.cross(along) / RADIUS, 0.24);
    }

    // If a downward sweep traps the ball against a support, keep the base
    // above it and let the ball roll out instead of forcing it through the deck.
    pub(super) fn under_base(&mut self, p: Vec3, item: &mut Target) -> bool {
        if p.y > item.pose.translation.y || p.y + RADIUS <= item.pose.translation.y {
            return false;
        }
        let Some((n, _)) = item.contact(p) else {
            return false;
        };
        if n.y >= -0.1 {
            return false;
        }
        let away = (p - item.pose.translation)
            .with_y(0.)
            .normalize_or(item.pose.rotation * Vec3::Z);
        self.velocity += away * (0.78 - self.velocity.dot(away)).max(0.);
        item.pose.translation.y = p.y + RADIUS;
        true
    }

    // Substep even a one-frame jump from the floor to the cursor. A thin
    // laptop base can otherwise pass all the way through a resting ball.
    pub(super) fn sweep(
        &mut self,
        p: &mut Vec3,
        prop: &mut Target,
        to: Transform,
        dt: f32,
        room: &Room,
    ) {
        let from = prop.pose;
        let delta = to.translation - from.translation;
        let steps = ((delta.length() + from.rotation.angle_between(to.rotation) * 0.25)
            / (RADIUS * 0.35))
            .ceil()
            .clamp(1., 160.) as usize;
        let velocity = (delta / dt.max(0.001)).clamp_length_max(3.);
        let mut stopped = false;
        for step in 1..=steps {
            let k = step as f32 / steps as f32;
            prop.pose.translation = from.translation.lerp(to.translation, k);
            prop.pose.rotation = from.rotation.slerp(to.rotation, k);
            if delta.y < 0. && !stopped && self.under_base(*p, prop) {
                stopped = true;
            }
            if stopped {
                prop.pose.translation.y = p.y + RADIUS;
                continue;
            }
            if let Some((n, depth)) = prop.contact(*p) {
                *p += n * depth;
                self.velocity += n * (velocity - self.velocity).dot(n).max(0.);
                self.displace(p, Vec3::ZERO, room);
            }
        }
    }
}

pub(crate) fn overlap(p: Vec3, body: Body, base: Transform) -> Option<(Vec3, f32)> {
    let mut half = body.half();
    let local =
        base.rotation.inverse() * (p - base.translation) - Vec3::Y * (half.y + body.gap * 0.5);
    half.y -= body.gap * 0.5;
    if (local.abs() - half).max_element() >= RADIUS {
        return None;
    }
    let closest = if body.round {
        let xz = local.xz().clamp_length_max(half.x);
        Vec3::new(xz.x, local.y.clamp(-half.y, half.y), xz.y)
    } else {
        local.clamp(-half, half)
    };
    let delta = local - closest;
    let distance = delta.length();
    if distance >= RADIUS {
        return None;
    }
    if let Some(n) = delta.try_normalize() {
        return Some((base.rotation * n, RADIUS - distance));
    }
    let gaps = half - local.abs();
    let i = gaps.min_position();
    let mut axis = Vec3::ZERO;
    axis[i] = local[i].signum();
    Some((base.rotation * axis, RADIUS + gaps[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rebounds_from_monitor_and_open_laptop() {
        let mut room = Room::initial();
        let laptop = room.display;
        for (center, front, min_rebound) in [
            (Vec3::new(-2.66, 1.27, -0.185), Vec3::Z, 3.),
            // The laptop, unlike the mounted monitor, takes some momentum.
            (laptop.translation, laptop.rotation * Vec3::Z, 0.6),
        ] {
            let start = center + front * 0.39 + Vec3::Y * 0.047;
            let mut t = Transform::from_translation(start);
            let mut ball = Ball {
                velocity: -front * 9.,
                ..default()
            };
            for _ in 0..4 {
                ball.step(&mut t, 1. / 60., &mut room);
                assert!((t.translation - center).dot(front) > 0.079, "{t:?}");
            }
            assert!(
                ball.velocity.dot(front) > min_rebound,
                "rebound {:?}",
                ball.velocity
            );
            let mut held = start;
            for _ in 0..3 {
                ball.carry(&mut held, center - front * 0.2, 1. / 30., &room);
            }
            assert!((held - center).dot(front) > 0.045, "held {held:?}");
        }
    }

    #[test]
    fn rail_stops_low_throws_but_allows_lobs_on_three_sides() {
        let mut room = Room::initial();
        for (edge, away) in [
            (Vec3::new(0., 0., -6.), Vec3::NEG_Z),
            (Vec3::new(4.43, 0., -5.36), Vec3::X),
            (Vec3::new(-4.43, 0., -5.36), Vec3::NEG_X),
        ] {
            for y in [0.6, 1.55] {
                let mut t = Transform::from_translation(edge - away * 0.85 + Vec3::Y * y);
                let mut ball = Ball::default();
                ball.launch(away);
                for _ in 0..16 {
                    ball.step(&mut t, 1. / 60., &mut room);
                }
                let travel = (t.translation - edge).dot(away);
                assert!(
                    if y > 1. { travel > 0.45 } else { travel < -0.4 },
                    "edge {edge:?}, height {y}, end {t:?}"
                );
            }
        }
        let mut t = Transform::from_xyz(-3.7, 0.33, -3.95);
        let mut ball = Ball::default();
        ball.launch(Vec3::NEG_X);
        for _ in 0..12 {
            ball.step(&mut t, 1. / 60., &mut room);
        }
        assert!(t.translation.x < -4.7);
    }

    #[test]
    fn carried_ball_fits_both_openings_and_rebounds_from_the_ceilings() {
        let mut room = Room::initial();
        for (door, inside, wall_z, ceiling) in [
            (garden::KITCHEN, -1., -4.70, 0.81),
            (garden::BATH, 1., -4.58, 2.62),
        ] {
            let y = garden::level(door) + 1.25;
            for (height, z, passes) in [
                (y, door.y, true),
                (y, wall_z, false),
                (y + 1., door.y, false),
            ] {
                for dx in [-0.55, 0.55] {
                    let mut p = Vec3::new(door.x - dx, height, z);
                    let target = Vec3::new(door.x + dx, height, z);
                    let mut ball = Ball::default();
                    for _ in 0..5 {
                        ball.carry(&mut p, target, 1. / 30., &room);
                    }
                    assert_eq!((p.x - door.x) * dx > 0., passes, "{p}");
                }
            }
            let mut t = Transform::from_xyz(door.x + inside, y, door.y);
            let mut ball = Ball::default();
            ball.launch(Vec3::Y);
            for _ in 0..18 {
                ball.step(&mut t, 1. / 60., &mut room);
                assert!(t.translation.y + RADIUS <= ceiling + 0.001);
            }
            assert!(ball.velocity.y < 0.);
        }
    }

    #[test]
    fn landing_rail_separates_the_stairs_from_the_kitchen_window() {
        let room = Room::initial();
        for height in [0.55, 1.55] {
            let mut ball = Ball::default();
            let mut p = Vec3::new(-11.98, -2.04 + height, -6.99);
            let target = p + Vec3::X;
            for _ in 0..5 {
                ball.carry(&mut p, target, 1. / 30., &room);
            }
            assert_eq!(p.x > -11.55, height > 1., "{p}");
        }
    }

    #[test]
    fn seated_ball_stays_put() {
        let mut room = Room::initial();
        let mut t = home_pose();
        let mut ball = Ball::default();
        for _ in 0..240 {
            ball.step(&mut t, 1. / 60., &mut room);
        }
        assert_eq!(t, home_pose());
    }

    #[test]
    fn bounces_and_settles_on_table() {
        // A clear patch at the near corner, away from the laptop and phone.
        let mut t = Transform::from_xyz(1.80, 1.7, -0.26);
        let mut ball = Ball::default();
        let mut room = Room::initial();
        let mut bounced = false;
        for _ in 0..360 {
            ball.step(&mut t, 1. / 60., &mut room);
            assert!(t.translation.y >= 0.49 + RADIUS - 0.001);
            bounced |= ball.velocity.y > 1.;
        }
        assert!(bounced);
        assert!(ball.velocity.length() < 0.01);
        assert!((t.translation.y - 0.4901 - RADIUS).abs() < 0.001);
    }
    #[test]
    fn reaches_deck_through_opening_but_not_through_glass() {
        let mut room = Room::initial();
        for x in [0., -2.] {
            let mut t = Transform::from_xyz(x, 1., -1.);
            let mut ball = Ball::default();
            ball.launch(Vec3::NEG_Z);
            for _ in 0..24 {
                ball.step(&mut t, 1. / 60., &mut room);
            }
            assert_eq!(t.translation.z < crate::walk::WINDOWS, x == 0.);
        }
    }
}
