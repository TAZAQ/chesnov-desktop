use crate::garden;
use bevy::prelude::*;

pub const HALF_WIDTH: f32 = 4.5;
pub const BACK: f32 = 8.7;
pub const DECK: f32 = -6.0;
pub const WINDOWS: f32 = -2.0;
pub const OPENING: f32 = 1.55;
pub const EYE: f32 = 1.55;
pub const RADIUS: f32 = 0.26;
#[cfg(test)]
pub const LAPTOP_YAW: f32 = 1.086;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Day,
    Sunset,
    Dusk,
    Dawn,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sandals {
    #[default]
    Hall,
    Terrace,
    Worn,
}

impl Sandals {
    fn moved(&mut self, from: Vec2, to: Vec2) {
        use Sandals::*;
        // Only collect the pair at its own exit. The window line extends
        // through the garden, so check the width of each opening as well.
        match *self {
            Hall if from.y <= BACK && to.y > BACK && garden::at_door(to) => *self = Worn,
            Terrace if from.y >= WINDOWS && to.y < WINDOWS && to.x.abs() < OPENING => *self = Worn,
            // A toe over the threshold doesn't count. Wait until the
            // character's entire footprint is on the room side.
            Worn if from.y < WINDOWS + RADIUS
                && to.y >= WINDOWS + RADIUS
                && garden::indoors(to) =>
            {
                *self = Terrace
            }
            Worn if from.y > BACK - RADIUS && to.y <= BACK - RADIUS && garden::indoors(to) => {
                *self = Hall
            }
            _ => {}
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footfall {
    pub number: u16,
    pub grass: u8,
    pub barefoot: bool,
}

#[derive(Resource, Clone)]
pub struct Walk {
    pub rest: Option<crate::seating::Rest>,
    pub zoom: f32,
    pub lift_blocked: bool,
    pub work_blocked: bool,
    pub ball_at: Vec3,
    pub room: crate::world::Room,
    pub opening: Option<f32>,
    pub eye: f32,
    pub roll: f32,
    pub inspecting: bool,
    pub focus: f32,
    pub position: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    pub lit: bool,
    pub hud: bool,
    pub wind: bool,
    pub steam: f32,
    pub muted: bool,
    pub stride: f32,
    pub footfall: Footfall,
    pub sandals: Sandals,
    pub light: Light,
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            rest: None,
            zoom: 0.,
            lift_blocked: false,
            work_blocked: false,
            ball_at: Vec3::ZERO,
            room: crate::world::Room::initial(),
            opening: None,
            eye: EYE,
            roll: 0.,
            inspecting: false,
            focus: 0.,
            position: Vec2::new(0.0, 3.24),
            yaw: 0.0,
            pitch: -0.095,
            lit: false,
            hud: true,
            wind: true,
            steam: 0.,
            muted: false,
            stride: 0.,
            footfall: default(),
            sandals: default(),
            light: Light::Day,
        }
    }
}

pub const RISE: f32 = 4.25;

pub fn begin() -> Walk {
    let mut walk = Walk::default();
    walk.rise(0.);
    walk
}

pub fn opening(
    time: Res<Time>,
    mut walk: ResMut<Walk>,
    room: Option<Res<crate::scene::Bulb>>,
    garden: Option<Res<crate::scene::ForestReady>>,
    keys: Res<ButtonInput<KeyCode>>,
    window: Single<&Window>,
    (shaders, mut wait): (Option<Res<crate::pacing::ShaderWarmup>>, Local<f32>),
) {
    let Some(t) = walk.opening else { return };
    if !window.focused || room.is_none() {
        return;
    }
    if keys.just_pressed(KeyCode::Space)
        || keys.any_pressed([KeyCode::KeyW, KeyCode::KeyA, KeyCode::KeyS, KeyCode::KeyD])
    {
        walk.rise(RISE);
        return;
    }
    // Keep the eye on the ceiling until both scenes exist. Never jump
    // over a segment because an asynchronous upload took a long frame.
    if t >= 0.46 {
        if garden.is_none() {
            return;
        }
        if *wait < 3. && shaders.is_some_and(|s| s.pending()) {
            *wait += time.delta_secs();
            return;
        }
    }
    walk.rise(t + time.delta_secs().min(1. / 30.));
}

impl Walk {
    pub fn rise(&mut self, t: f32) {
        let curve = |lo: f32, hi: f32| {
            let a = ((t - lo) / (hi - lo)).clamp(0., 1.);
            a * a * (3. - 2. * a)
        };
        let roll = curve(0.24, 1.58);
        let sit = curve(0.55, 2.03);
        let turn = curve(1.13, 2.41);
        let stand = curve(2.42, 3.54);
        let settle = curve(3.43, 4.24);
        self.position = Vec2::new(
            -2.51 + 0.355 * turn + 0.785 * stand + 0.104 * settle,
            4.65 - 0.57 * sit - 0.126 * stand,
        );
        self.yaw = -0.14 - 0.27 * roll - 0.66 * turn + 0.908 * curve(2.59, 4.19);
        let bed = self.room.bed;
        self.position = bed
            .transform_point(Vec3::new(
                self.position.x + 2.735,
                0.,
                self.position.y - 4.05,
            ))
            .xz();
        self.yaw += bed.rotation.to_euler(EulerRot::YXZ).0;
        self.pitch = 1.485 - 1.42 * roll - 0.798 * curve(1., 2.05) + 0.26 * curve(2.05, 2.75)
            - 0.086 * curve(2.73, 3.06)
            + 0.454 * curve(3., 4.18);
        self.eye = 0.834 + 0.379 * sit - 0.058 * curve(2.13, 2.52) + 0.425 * stand - 0.03 * settle;
        self.roll = 0.077 * (1. - roll) - 0.071 * (roll - turn) + 0.034 * (stand - settle);
        self.opening = (t < RISE).then_some(t);
    }
}

impl Walk {
    pub fn next_light(&mut self) {
        // Sunset turns on the lamp. Keep a manual override into the evening.
        match self.light {
            Light::Day => self.lit = true,
            Light::Dusk | Light::Dawn => self.lit = false,
            Light::Sunset => {}
        }
        self.light = match self.light {
            Light::Day => Light::Sunset,
            Light::Sunset => Light::Dusk,
            Light::Dusk => Light::Dawn,
            Light::Dawn => Light::Day,
        };
    }

    pub fn camera(&self) -> Transform {
        let mut view = Transform::from_xyz(
            self.position.x,
            self.eye + garden::level(self.position),
            self.position.y,
        )
        .with_rotation(Quat::from_euler(
            EulerRot::YXZ,
            self.yaw,
            self.pitch,
            self.roll,
        ));
        if self.focus > 0. {
            let t = self.focus * self.focus * (3. - 2. * self.focus);
            view.translation = view.translation.lerp(
                self.room
                    .display
                    .transform_point(Vec3::new(0., 0.076, 0.234)),
                t,
            );
            view.rotation = view.rotation.slerp(
                self.room.display.rotation * Quat::from_rotation_x(-0.313),
                t,
            );
        }
        view
    }

    pub fn can_read_screen(&self) -> bool {
        let view = self.camera();
        let delta = self.room.display.translation - view.translation;
        let front = self.room.display.rotation * Vec3::Z;
        delta.length() < 2.12
            && delta.dot(front) < -0.29
            && view.forward().dot(delta.normalize()) > 0.74
    }

    pub fn focus_step(&mut self, dt: f32) {
        let dir = if self.inspecting { 1. } else { -1. };
        self.focus = (self.focus + dir * dt / 0.46).clamp(0., 1.);
    }

    pub fn look(&mut self, radians: Vec2) {
        self.yaw = (self.yaw - radians.x).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch - radians.y).clamp(-1.42, 1.42);
    }

    // Substeps prevent crossing the glazing even during a slow frame.
    pub fn walk(&mut self, axes: Vec2, seconds: f32) {
        if axes == Vec2::ZERO {
            return;
        }
        let speed = if self.indoors() || self.on_deck() {
            3.
        } else {
            1.96
        };
        let delta = Mat2::from_angle(-self.yaw) * axes.clamp_length_max(1.0) * (speed * seconds);
        let steps = (delta.length() / (RADIUS * 0.5)).ceil().max(1.0) as u32;
        let step = delta / steps as f32;
        for _ in 0..steps {
            let start = self.position;
            for axis in [Vec2::X, Vec2::Y] {
                let next = self.position + step * axis;
                if self.room.clear(next) {
                    self.position = next;
                }
            }
            let traveled = self.position - start;
            if traveled == Vec2::ZERO {
                continue;
            }
            self.sandals.moved(start, self.position);
            let left = self.footfall.number.is_multiple_of(2);
            let length = if left { 0.842 } else { 0.884 };
            self.stride += traveled.length();
            if self.stride >= length {
                self.stride -= length;
                if let Some(grass) = garden::grass_share(self.position, traveled.normalize(), left)
                {
                    self.footfall = Footfall {
                        // Zero is the mixer's reset event. Retain the correct
                        // left/right parity after a long uninterrupted walk.
                        number: self.footfall.number.checked_add(1).unwrap_or(2),
                        grass,
                        barefoot: self.sandals != Sandals::Worn,
                    };
                }
            }
        }
    }

    pub fn can_reach_lamp(&self) -> bool {
        let eye = self.camera();
        let to_lamp = self.room.lamp - eye.translation;
        self.indoors() && to_lamp.length() <= 2.25 && eye.forward().dot(to_lamp.normalize()) > 0.955
    }

    pub fn interact(&mut self) {
        if self.inspecting || self.can_read_screen() {
            self.inspecting = !self.inspecting;
        } else if self.can_reach_lamp() {
            self.lit = !self.lit;
        }
    }

    pub fn on_deck(&self) -> bool {
        (self.position.y < WINDOWS
            && self.position.y >= DECK
            && self.position.x.abs() <= HALF_WIDTH)
            || garden::bridge(self.position)
    }

    pub fn indoors(&self) -> bool {
        garden::indoors(self.position)
            || garden::cookhouse(self.position)
            || garden::banya(self.position)
    }
}

impl crate::world::Room {
    pub fn clear(&self, p: Vec2) -> bool {
        self.clear_except(p, 0..0)
    }
    pub fn clear_except(&self, p: Vec2, skip: std::ops::Range<usize>) -> bool {
        if garden::on_floor(p, Vec2::splat(RADIUS)) {
            if (p.y - WINDOWS).abs() < RADIUS + 0.055 && p.x.abs() > OPENING - RADIUS {
                return false;
            }
        } else if garden::annex_level(p).is_none() {
            if !garden::outside_clear(p) {
                return false;
            }
            // Only the trail is free of building and furniture collisions.
            if p.y > -41. && p.y <= garden::TRAILHEAD {
                return true;
            }
        }
        !self
            .solids
            .iter()
            .enumerate()
            .any(|(i, (b, t))| !skip.contains(&i) && b.blocks(*t, p, RADIUS))
    }
}
#[cfg(test)]
fn clear(p: Vec2) -> bool {
    crate::world::Room::initial().clear(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leave_bed_facing_the_terrace() {
        let mut walk = begin();
        assert!(walk.camera().forward().y > 0.98);
        for i in 1..=255 {
            let before = walk.camera();
            walk.rise(i as f32 / 60.);
            assert!(walk.camera().translation.distance(before.translation) < 0.035);
            assert!(walk.camera().rotation.angle_between(before.rotation) < 0.06);
        }
        assert!(walk.opening.is_none() && clear(walk.position));
        assert!((walk.eye - EYE).abs() < 0.001);
        for (x, z) in [(-1.97, 6.1), (-1.97, 3.2), (0., 3.2), (0., -2.95)] {
            go_to(&mut walk, x, z);
        }
        assert!(walk.on_deck());
        assert!(!clear(Vec2::new(-3.18, 7.28)));
    }

    #[test]
    fn through_the_opening_and_back() {
        let mut visitor = Walk::default();
        visitor.walk(Vec2::NEG_Y, 4.0);
        assert!(visitor.on_deck());
        assert!((DECK + RADIUS..DECK + 0.42).contains(&visitor.position.y));
        visitor.walk(Vec2::Y, 3.4);
        assert!(!visitor.on_deck());
        assert!(visitor.position.distance(Walk::default().position) < 0.4);
    }

    #[test]
    fn glazing_and_desk_block_large_steps() {
        let mut visitor = Walk {
            position: Vec2::new(-2.0, 2.0),
            yaw: 0.0,
            ..default()
        };
        visitor.walk(Vec2::NEG_Y, 2.5);
        assert!(visitor.position.y >= 0.55 + RADIUS);
        visitor.position = Vec2::new(2.0, -1.27);
        assert!(visitor.room.clear(visitor.position));
        visitor.walk(Vec2::NEG_Y, 2.5);
        assert!(!visitor.on_deck());
        visitor.walk(Vec2::NEG_X, 0.5);
        visitor.walk(Vec2::NEG_Y, 1.0);
        assert!(visitor.on_deck());
    }

    #[test]
    fn read_laptop_and_return_to_original_pose() {
        let mut visitor = Walk {
            position: Vec2::new(2.99, 0.68),
            yaw: LAPTOP_YAW,
            pitch: -0.55,
            ..default()
        };
        let start = visitor.camera();
        assert!(visitor.can_read_screen());
        visitor.interact();
        for _ in 0..30 {
            visitor.focus_step(1. / 60.);
        }
        assert!((visitor.camera().translation - Vec3::new(1.982, 0.627, 0.147)).length() < 0.3);
        assert!(!visitor.lit);
        visitor.interact();
        for _ in 0..30 {
            visitor.focus_step(1. / 60.);
        }
        assert_eq!(visitor.camera(), start);
        visitor.yaw += std::f32::consts::PI;
        assert!(!visitor.can_read_screen());
    }

    #[test]
    fn lamp_needs_proximity_and_direction() {
        let mut visitor = Walk {
            position: Vec2::new(-1.68, 3.7),
            yaw: 0.0,
            ..default()
        };
        visitor.interact();
        assert!(!visitor.lit);
        visitor.walk(Vec2::NEG_Y, 0.8);
        visitor.look(Vec2::new(std::f32::consts::PI, 0.0));
        visitor.interact();
        assert!(!visitor.lit);
        visitor.look(Vec2::new(std::f32::consts::PI, 0.15));
        visitor.interact();
        assert!(visitor.lit);
        visitor.interact();
        assert!(!visitor.lit);
    }

    #[test]
    fn daylight_starts_dark_and_resets_the_lamps_next_morning() {
        let mut visitor = Walk::default();
        assert!(!visitor.lit);
        visitor.next_light();
        assert!(visitor.lit);
        visitor.lit = false;
        visitor.next_light();
        assert!(!visitor.lit);
        visitor.lit = true;
        visitor.next_light();
        assert_eq!(visitor.light, Light::Dawn);
        visitor.next_light();
        assert_eq!(visitor.light, Light::Day);
        assert!(!visitor.lit);
    }

    #[test]
    fn speed_is_constant_and_pitch_does_not_change_travel() {
        let mut visitor = Walk::default();
        let start = visitor.position;
        visitor.look(Vec2::new(0.0, -20.0));
        visitor.walk(Vec2::new(1.0, -1.0), 0.25);
        assert!((visitor.position.distance(start) - 0.75).abs() < 0.001);
        assert!(visitor.camera().forward().y < 1.0);
    }

    #[test]
    fn stepping_back_stops_at_the_bookshelf() {
        let mut visitor = Walk::default();
        visitor.walk(Vec2::Y, 1.0);
        assert!(visitor.position.y > Walk::default().position.y);
        assert!(visitor.position.y <= 4.86 - RADIUS);
    }
}
#[cfg(test)]
fn go_to(walk: &mut Walk, x: f32, z: f32) {
    let dst = Vec2::new(x, z);
    for _ in 0..800 {
        let delta = dst - walk.position;
        if delta.length() < 0.019 {
            return;
        }
        let last = walk.camera().translation;
        walk.walk(Mat2::from_angle(walk.yaw) * delta.normalize(), 1. / 90.);
        let now = walk.camera().translation;
        assert!((now.y - last.y).abs() < 0.049, "jump {last} {now}");
        assert_ne!(last, now, "stuck at {last} going to {dst}");
    }
    panic!("didn't reach {dst} from {}", walk.position)
}

#[test]
fn kitchen_library_and_grill_have_clear_approaches() {
    let mut walk = Walk::default();
    let route = [
        (0., -3.85),
        (5.64, -3.85),
        (7.21, -3.85),
        (9.94, -3.85),
        (9.94, -5.13),
        (9.94, -2.16),
    ];
    for &(x, z) in route.iter().chain(route.iter().rev()) {
        go_to(&mut walk, x, z);
    }
    go_to(&mut walk, 0., 3.24);
    let route = [
        (2.10, 3.10),
        (3.10, 3.78),
        (2.51, 5.37),
        (2.51, 6.99),
        (3.98, 6.99),
        (4.03, 7.35),
    ];
    for &(x, z) in route.iter().chain(route.iter().rev()) {
        go_to(&mut walk, x, z);
    }
    let pavilion = crate::garden::pavilion();
    walk.position = Vec2::new(4.92, -11.08);
    let route = [
        (0., 2.05),
        (1.89, 2.05),
        (3.15, 1.22),
        (3.15, 0.43),
        (3.97, 0.48),
        (3.97, 2.49),
    ];
    for &(x, z) in route.iter().chain(route.iter().rev()) {
        let p = pavilion.transform_point(Vec3::new(x, 0., z));
        go_to(&mut walk, p.x, p.z);
    }
}

#[test]
fn walk_from_home_to_both_rooms_of_the_banya_and_back() {
    let mut walk = Walk::default();
    let route = [
        (0., 3.24),
        (0., garden::WEST),
        (-5.86, garden::WEST),
        (-5.87, -5.64),
        (-4.67, -7.9),
        (-1.95, -9.55),
        (-1.30, -10.15),
        (-1.35, -11.48),
        (-4.42, -11.48),
        (-5.37, -11.48),
        (-7.16, -11.40),
        (-8.37, -11.33),
        (-9.12, -11.33),
        (-9.45, -11.77),
        (-9.45, -12.30),
        (-9.45, -11.77),
        (-9.12, -11.33),
        (-9.07, -10.76),
        (-9.82, -10.76),
        (-9.07, -10.76),
        (-9.12, -11.33),
        (-8.37, -11.33),
        (-7.20, -11.40),
        (-7.20, -13.27),
        (-8.95, -13.50),
    ];
    for &(x, z) in route.iter().chain(route.iter().rev()) {
        go_to(&mut walk, x, z);
        if x < -5.35 && z < -10.2 {
            assert!(walk.indoors());
            assert!(garden::grass_share(walk.position, Vec2::X, true).is_none());
        }
    }
    for (x, z) in [
        (7., -6.3),
        (10.72, -3.48),
        (5.8, -4.7),
        (-6.22, -13.42),
        (-8., -14.1),
        (-9.39, -13.1),
        (-4.54, -10.59),
        (-10.58, -10.83),
    ] {
        assert!(!clear(Vec2::new(x, z)), "missing solid {x} {z}");
    }
}

#[test]
fn expanded_bay_and_front_landing_have_solid_edges() {
    assert!(clear(Vec2::new(4.52, 7.61)));
    assert!(!clear(Vec2::new(5.31, 7.28)));
    assert!(!clear(Vec2::new(5.03, 5.93)));
    assert!(clear(Vec2::new(2.46, 10.37)));
    assert_eq!(garden::level(Vec2::new(2.46, 10.37)), 0.);
    assert!(!clear(Vec2::new(3.91, 10.37)));
    let logs = garden::pavilion().transform_point(Vec3::new(4.82, 0., 1.27));
    assert!(!clear(logs.xz()));
}

#[test]
fn downhill_to_pier_and_back() {
    use crate::lake::{ROUTE, WATER_Y};
    let mut walk = Walk {
        position: Vec2::new(-0.48, -18.31),
        ..default()
    };
    let start = walk.position;
    for p in ROUTE {
        go_to(&mut walk, p.x, p.y);
    }
    assert!((garden::level(walk.position) - WATER_Y - 0.30).abs() < 0.001);
    assert!(garden::grass_share(walk.position, Vec2::NEG_Y, true).is_none());
    for p in ROUTE.iter().rev() {
        go_to(&mut walk, p.x, p.y);
    }
    go_to(&mut walk, start.x, start.y);
}

#[test]
fn garden_loop_both_ways() {
    use crate::garden::{DOOR, WEST};
    let route = [
        (0., 3.12),
        (1.98, 3.12),
        (1.98, 6.56),
        (DOOR, 6.56),
        (DOOR, 9.320),
        (DOOR, 12.28),
        (1.72, 12.36),
        (-3.4, 10.610),
        (-5.65, 9.000),
        (-5.97, 2.914),
        (-5.86, WEST),
        (-5.87, -5.64),
        (-4.67, -7.9),
        (-1.95, -9.55),
        (-1.30, -10.15),
        (-1.65, -12.17),
        (-2.65, -13.97),
        (-2.31, -15.43),
        (-0.76, -16.98),
        (-0.48, -18.31),
        (-3.36, -20.4),
        (-0.48, -18.31),
        (-0.76, -16.98),
        (-2.31, -15.43),
        (-2.65, -13.97),
        (-1.65, -12.17),
        (-1.30, -10.15),
        (0.17, -10.34),
        (1.84, -10.02),
        (3.36, -10.14),
        (4.92, -11.08),
        (5.98, -12.27),
        (6.19, -12.61),
        (5.98, -12.27),
        (4.92, -11.08),
        (3.36, -10.14),
        (1.84, -10.02),
        (0.17, -10.34),
        (-1.30, -10.15),
        (-1.95, -9.55),
        (-4.67, -7.9),
        (-5.87, -5.64),
        (-5.86, WEST),
        (-4.07, WEST),
        (0., WEST),
        (0., 0.),
        (0., 3.12),
    ];
    let mut walk = Walk::default();
    for &(x, z) in route.iter().chain(route.iter().rev()) {
        go_to(&mut walk, x, z);
        assert_eq!(
            walk.indoors(),
            (WINDOWS..=BACK).contains(&z) && x.abs() < HALF_WIDTH
        );
        if x == 6.19 {
            assert!(garden::shelter(walk.position))
        }
    }
    assert!(walk.indoors());
    assert!(walk.footfall.number > 65);
    assert_eq!(walk.sandals, Sandals::Hall);
}
#[test]
fn sandals_travel_with_the_wearer_only() {
    use Sandals::*;
    use garden::{DOOR, WEST};
    let mut p = Walk::default();
    let mut through = |route: &[(f32, f32)], expected| {
        for &(x, z) in route {
            go_to(&mut p, x, z);
        }
        assert_eq!(p.sandals, expected, "at {}", p.position);
    };
    through(&[(0., WEST), (-5.96, WEST)], Hall);
    through(
        &[
            (0., WEST),
            (0., 3.12),
            (1.98, 3.12),
            (1.98, 6.56),
            (DOOR, 6.56),
            (DOOR, 8.568),
        ],
        Hall,
    );
    through(
        &[
            (DOOR, 8.980),
            (DOOR, 12.28),
            (1.72, 12.36),
            (-3.4, 10.610),
            (-5.65, 9.000),
            (-5.97, 2.914),
            (-5.86, WEST),
        ],
        Worn,
    );
    through(
        &[(-4.07, WEST), (0., WEST), (0., WINDOWS + 0.1), (0., WEST)],
        Worn,
    );
    through(&[(0., WINDOWS + 0.32)], Terrace);
    through(
        &[
            (0., 3.12),
            (1.98, 3.12),
            (1.98, 6.56),
            (DOOR, 6.56),
            (DOOR, 12.28),
            (1.01, 12.32),
            (DOOR, 12.28),
        ],
        Terrace,
    );
    assert!(p.footfall.barefoot);
    for &(x, z) in &[
        (DOOR, 6.56),
        (1.98, 6.56),
        (1.98, 3.12),
        (0., 3.12),
        (0., -1.6),
    ] {
        go_to(&mut p, x, z);
    }
    assert_eq!(p.sandals, Terrace);
    go_to(&mut p, 0., WEST);
    assert_eq!(p.sandals, Worn);
    go_to(&mut p, 0., -1.);
    assert_eq!(p.sandals, Terrace);
}

#[test]
fn walk_around_the_reading_bay_and_kitchen_both_ways() {
    use garden::DOOR;
    let route = [
        (0., 3.12),
        (1.98, 3.12),
        (1.98, 6.56),
        (DOOR, 6.56),
        (2.46, 9.320),
        (2.46, 12.28),
        (3.18, 12.31),
        (4.58, 11.50),
        (5.55, 10.10),
        (6.16, 6.634),
        (6.16, 1.757),
        (9.5, -0.5),
        (11.72, -0.66),
        (11.72, -7.0),
        (7.5, -7.3),
        (5.09, -7.21),
        (4.13, -8.4),
        (3.36, -10.14),
        (4.92, -11.08),
        (5.98, -12.27),
        (6.19, -12.61),
    ];
    let mut p = Walk::default();
    for &(x, z) in route.iter().chain(route.iter().rev()) {
        go_to(&mut p, x, z);
        if z > BACK || x > 4.5 {
            assert_eq!(p.sandals, Sandals::Worn);
        }
        if z == 1.757 {
            assert!(!p.footfall.barefoot && p.footfall.grass == 255);
        }
    }
    assert_eq!(p.sandals, Sandals::Hall);
}

#[test]
fn edge_of_trail_can_mix_surfaces_per_foot() {
    let mut mixed = false;
    let mut split = false;
    for i in -80..=80 {
        let p = Vec2::new(-5.96 + i as f32 * 0.01, 2.);
        let at = |left| garden::grass_share(p, Vec2::NEG_Y, left).unwrap();
        mixed |= (1..255).contains(&at(true));
        split |= at(true) == 0 && at(false) == 255;
    }
    assert!(mixed && split);
}

#[test]
fn foot_contacts_follow_ground_not_time() {
    let mut p = Walk {
        position: Vec2::new(-5.96, 2.),
        ..default()
    };
    p.walk(Vec2::NEG_Y, 0.46);
    assert_eq!(
        p.footfall,
        Footfall {
            number: 1,
            grass: 0,
            barefoot: true
        }
    );
    p.position = Vec2::new(0., -3.);
    p.walk(Vec2::NEG_Y, 0.32);
    assert_eq!(p.footfall.number, 1);
    p.position = Vec2::new(1., -7.);
    p.walk(Vec2::NEG_Y, 0.46);
    assert_eq!(
        p.footfall,
        Footfall {
            number: 2,
            grass: 255,
            barefoot: true
        }
    );
    p.walk(Vec2::ZERO, 10.);
    assert_eq!(p.footfall.number, 2);
    p.position = Vec2::new(2.65, -55.32);
    p.walk(Vec2::NEG_Y, 7.);
    assert!(
        (-55.48..-55.32).contains(&p.position.y),
        "edge of pier at {}",
        p.position.y
    );
    let before = p.footfall;
    p.walk(Vec2::NEG_Y, 1.);
    assert_eq!(p.footfall, before);
    assert!(!clear(Vec2::new(6.7, -13.42)));
    assert!(!clear(Vec2::new(4.4, -5.3)));
    assert!(!clear(Vec2::new(-4.48, -3.49)));
    assert!(!clear(Vec2::new(-4.48, 1.75)));
    assert!(!clear(Vec2::new(0., 5.46)));
}
