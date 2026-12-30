//! The basketball is one persistent entity. Picking it up suspends the
//! fixed-step integrator until release, including a walk through either exit.
use super::{Hands, open_space, stand};
use crate::{garden, walk::Walk, world::Room};
use bevy::{
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub(super) const RADIUS: f32 = 0.12;
const MASS: f32 = 0.62;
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

// Past the window line, use physical slats and the deck skirt instead of
// the pedestrian boundary. The door, walls and glazing still block throws.
fn clear(p: Vec2) -> bool {
    if p.y < crate::walk::WINDOWS - RADIUS - 0.03 {
        garden::forest_clear(p)
    } else {
        open_space(p, RADIUS)
    }
}

#[derive(Component, Default)]
pub(crate) struct Ball {
    velocity: Vec3,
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
        }
    }

    fn step(&mut self, t: &mut Transform, dt: f32, room: &Room) {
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
            t.rotation = (Quat::from_scaled_axis(self.spin * h) * t.rotation).normalize();
        }
        if self.velocity.length_squared() < 0.0004 && self.spin.length_squared() < 0.1 {
            *self = default();
        }
    }

    fn displace(&mut self, p: &mut Vec3, delta: Vec3, room: &Room) {
        let prev = *p;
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
        if garden::indoors(p.xz()) {
            self.contact(p, Vec3::NEG_Y, p.y + RADIUS - 3.4, 0.7);
        }
        for &(body, base) in room
            .solids
            .iter()
            .chain(&room.ball_parts)
            .chain(&room.desk_parts)
        {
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
                self.contact(p, base.rotation * n, RADIUS - delta.length(), 0.74);
            }
        }
    }
}

pub(super) fn step_ball(
    time: Res<Time<Fixed>>,
    walk: Res<Walk>,
    hands: Res<Hands>,
    mut ball: Single<(&mut Ball, &mut Transform)>,
) {
    if hands.holding_ball() {
        return;
    }
    let (b, t) = &mut *ball;
    let mut next = **t;
    b.step(&mut next, time.delta_secs(), &walk.room);
    t.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rebounds_from_monitor_and_open_laptop() {
        let room = Room::initial();
        let laptop = room.display;
        for (center, front) in [
            (Vec3::new(-2.66, 1.27, -0.185), Vec3::Z),
            (laptop.translation, laptop.rotation * Vec3::Z),
        ] {
            let start = center + front * 0.39 + Vec3::Y * 0.047;
            let mut t = Transform::from_translation(start);
            let mut ball = Ball {
                velocity: -front * 9.,
                ..default()
            };
            for _ in 0..4 {
                ball.step(&mut t, 1. / 60., &room);
                assert!((t.translation - center).dot(front) > 0.079, "{t:?}");
            }
            assert!(ball.velocity.dot(front) > 3., "rebound {:?}", ball.velocity);
            let mut held = start;
            for _ in 0..3 {
                ball.carry(&mut held, center - front * 0.2, 1. / 30., &room);
            }
            assert!((held - center).dot(front) > 0.045, "held {held:?}");
        }
    }

    #[test]
    fn rail_stops_low_throws_but_allows_lobs_on_three_sides() {
        let room = Room::initial();
        for (edge, away) in [
            (Vec3::new(0., 0., -6.), Vec3::NEG_Z),
            (Vec3::new(4.43, 0., -3.84), Vec3::X),
            (Vec3::new(-4.43, 0., -4.65), Vec3::NEG_X),
        ] {
            for y in [0.6, 1.55] {
                let mut t = Transform::from_translation(edge - away * 0.85 + Vec3::Y * y);
                let mut ball = Ball::default();
                ball.launch(away);
                for _ in 0..16 {
                    ball.step(&mut t, 1. / 60., &room);
                }
                let travel = (t.translation - edge).dot(away);
                assert!(
                    if y > 1. { travel > 0.45 } else { travel < -0.4 },
                    "edge {edge:?}, height {y}, end {t:?}"
                );
            }
        }
        let mut t = Transform::from_xyz(-3.7, 0.33, garden::WEST);
        let mut ball = Ball::default();
        ball.launch(Vec3::NEG_X);
        for _ in 0..12 {
            ball.step(&mut t, 1. / 60., &room);
        }
        assert!(t.translation.x < -4.7);
    }

    #[test]
    fn seated_ball_stays_put() {
        let room = Room::initial();
        let mut t = home_pose();
        let mut ball = Ball::default();
        for _ in 0..240 {
            ball.step(&mut t, 1. / 60., &room);
        }
        assert_eq!(t, home_pose());
    }

    #[test]
    fn bounces_and_settles_on_table() {
        // A clear patch at the near corner, away from the laptop and phone.
        let mut t = Transform::from_xyz(1.80, 1.7, 1.08);
        let mut ball = Ball::default();
        let room = Room::initial();
        let mut bounced = false;
        for _ in 0..360 {
            ball.step(&mut t, 1. / 60., &room);
            assert!(t.translation.y >= 0.49 + RADIUS - 0.001);
            bounced |= ball.velocity.y > 1.;
        }
        assert!(bounced);
        assert!(ball.velocity.length() < 0.01);
        assert!((t.translation.y - 0.4901 - RADIUS).abs() < 0.001);
    }
    #[test]
    fn reaches_deck_through_opening_but_not_through_glass() {
        let room = Room::initial();
        for x in [0., -2.] {
            let mut t = Transform::from_xyz(x, 1., -1.);
            let mut ball = Ball::default();
            ball.launch(Vec3::NEG_Z);
            for _ in 0..24 {
                ball.step(&mut t, 1. / 60., &room);
            }
            assert_eq!(t.translation.z < crate::walk::WINDOWS, x == 0.);
        }
    }
}
