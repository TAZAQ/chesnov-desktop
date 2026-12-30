use bevy::prelude::*;

pub const HALF_WIDTH: f32 = 4.5;
pub const BACK: f32 = 5.5;
pub const DECK: f32 = -6.0;
pub const WINDOWS: f32 = -2.0;
pub const OPENING: f32 = 1.55;
pub const LAMP: Vec3 = Vec3::new(-1.68, 1.50, 0.13);
const EYE: f32 = 1.55;
const RADIUS: f32 = 0.26;
// Screen front points at the leather armchair by the bookcase.
pub const LAPTOP_YAW: f32 = 1.086;
const DISPLAY: Vec3 = Vec3::new(1.982, 0.627, 1.487);
fn laptop_front() -> Vec3 {
    Vec3::new(LAPTOP_YAW.sin(), 0., LAPTOP_YAW.cos())
}

// Collision footprints in metres, matched to assets/studio.glb.
pub const DESK: Rect = Rect {
    min: Vec2::new(-3.85, -0.5),
    max: Vec2::new(-1.48, 0.55),
};
const CHAIRS: [Vec2; 3] = [
    Vec2::new(3.64, 0.13),
    Vec2::new(3.6, 2.34),
    Vec2::new(-2.9, 1.22),
];
pub const TABLE: Rect = Rect {
    min: Vec2::new(1.63, 0.48),
    max: Vec2::new(2.57, 2.12),
};
pub const SHELF: Rect = Rect {
    min: Vec2::new(-1.28, 4.86),
    max: Vec2::new(1.28, BACK),
};
const PLANTS_AND_LANTERNS: [Vec2; 9] = [
    Vec2::new(3.85, -1.13),
    Vec2::new(-3.9, 4.70),
    Vec2::new(-3.95, -5.18),
    Vec2::new(-3.67, -1.24),
    Vec2::new(3.96, -5.3),
    Vec2::new(-3.67, -3.76),
    Vec2::new(3.83, 4.77),
    Vec2::new(2.81, -5.57),
    Vec2::new(-2.81, -5.57),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    Day,
    Sunset,
    Dusk,
}

#[derive(Resource, Clone)]
pub struct Walk {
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
    pub muted: bool,
    pub light: Light,
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            opening: None,
            eye: EYE,
            roll: 0.,
            inspecting: false,
            focus: 0.,
            position: Vec2::new(0.0, 4.34),
            yaw: 0.0,
            pitch: -0.095,
            lit: false,
            hud: true,
            wind: true,
            muted: false,
            light: Light::Day,
        }
    }
}

pub const RISE: f32 = 4.25;

pub const BED: Rect = Rect {
    min: Vec2::new(-3.495, 2.95),
    max: Vec2::new(-1.975, 5.15),
};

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
            Light::Dusk => self.lit = false,
            Light::Sunset => {}
        }
        self.light = match self.light {
            Light::Day => Light::Sunset,
            Light::Sunset => Light::Dusk,
            Light::Dusk => Light::Day,
        };
    }

    pub fn camera(&self) -> Transform {
        let mut view =
            Transform::from_xyz(self.position.x, self.eye, self.position.y).with_rotation(
                Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, self.roll),
            );
        if self.focus > 0. {
            let t = self.focus * self.focus * (3. - 2. * self.focus);
            view.translation = view
                .translation
                .lerp(DISPLAY + laptop_front() * 0.234 + Vec3::Y * 0.076, t);
            view.rotation = view
                .rotation
                .slerp(Quat::from_euler(EulerRot::YXZ, LAPTOP_YAW, -0.313, 0.), t);
        }
        view
    }

    pub fn can_read_screen(&self) -> bool {
        let view = self.camera();
        let delta = DISPLAY - view.translation;
        let front = laptop_front();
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
        let delta = Mat2::from_angle(-self.yaw) * axes.clamp_length_max(1.0) * (3.0 * seconds);
        let steps = (delta.length() / (RADIUS * 0.5)).ceil().max(1.0) as u32;
        let step = delta / steps as f32;
        for _ in 0..steps {
            for axis in [Vec2::X, Vec2::Y] {
                let next = self.position + step * axis;
                if clear(next) {
                    self.position = next;
                }
            }
        }
    }

    pub fn can_reach_lamp(&self) -> bool {
        let eye = self.camera();
        let to_lamp = LAMP - eye.translation;
        self.position.y > WINDOWS
            && to_lamp.length() <= 2.25
            && eye.forward().dot(to_lamp.normalize()) > 0.955
    }

    pub fn interact(&mut self) {
        if self.inspecting || self.can_read_screen() {
            self.inspecting = !self.inspecting;
        } else if self.can_reach_lamp() {
            self.lit = !self.lit;
        }
    }

    pub fn on_deck(&self) -> bool {
        self.position.y < WINDOWS
    }
}

fn clear(p: Vec2) -> bool {
    if p.x.abs() > HALF_WIDTH - RADIUS || p.y < DECK + RADIUS || p.y > BACK - RADIUS {
        return false;
    }
    if (p.y - WINDOWS).abs() < RADIUS + 0.055 && p.x.abs() > OPENING - RADIUS {
        return false;
    }
    ![DESK, TABLE, SHELF, BED]
        .iter()
        .any(|r| r.inflate(RADIUS).contains(p))
        && !PLANTS_AND_LANTERNS
            .iter()
            .any(|pot| pot.distance(p) < RADIUS + 0.34)
        && !CHAIRS.iter().any(|c| c.distance(p) < RADIUS + 0.52)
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
        walk.walk(Vec2::NEG_Y, 3.);
        assert!(walk.on_deck());
        assert!(!clear(BED.center()));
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
        assert!(visitor.position.y >= DESK.max.y + RADIUS);
        visitor.position = Vec2::new(2.0, -0.5);
        visitor.walk(Vec2::NEG_Y, 2.5);
        assert!(!visitor.on_deck());
        visitor.walk(Vec2::NEG_X, 0.5);
        visitor.walk(Vec2::NEG_Y, 1.0);
        assert!(visitor.on_deck());
    }

    #[test]
    fn read_laptop_and_return_to_original_pose() {
        let mut visitor = Walk {
            position: Vec2::new(2.99, 2.02),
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
        assert!((visitor.camera().translation - DISPLAY).length() < 0.3);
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
            position: Vec2::new(LAMP.x, 3.7),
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
        assert!(visitor.position.y <= SHELF.min.y - RADIUS);
    }
}
