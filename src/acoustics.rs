//! Two outside channels × two ears. Each channel enters through a half
//! of the opening and a quieter pane. Mirror the opening in the five
//! interior surfaces for first-order reflections, in metres.
use super::RATE;
use crate::{
    garden,
    walk::{BACK, HALF_WIDTH, OPENING, WINDOWS},
};
use bevy::prelude::*;

const HISTORY: usize = 2048;
const PATHS: usize = 14;
const SAMPLES_PER_M: f32 = RATE as f32 / 343.;

#[derive(Default, Clone, Copy)]
struct Tap {
    delay: Vec2,
    gain: Vec2,
    alpha: f32,
}

// Local X runs along the opening, local Z points into the room.
// Wall coordinates are relative to the centre of each doorway.
struct Building {
    door: Vec3,
    across: Vec3,
    walls: Vec2,
    depth: f32,
    ceiling: f32,
    half_opening: f32,
}

const BUILDINGS: [Building; 3] = [
    Building {
        door: Vec3::new(0., 0., WINDOWS),
        across: Vec3::X,
        walls: Vec2::new(-HALF_WIDTH, HALF_WIDTH),
        depth: BACK - WINDOWS,
        ceiling: 3.46,
        half_opening: OPENING,
    },
    Building {
        door: Vec3::new(-13., -2.04, -5.5),
        across: Vec3::Z,
        walls: Vec2::new(-2.45, 2.45),
        depth: 4.8,
        ceiling: 2.85,
        half_opening: 0.62,
    },
    Building {
        door: Vec3::new(6.5, 0., -3.72),
        across: Vec3::NEG_Z,
        walls: Vec2::new(-3.32, 1.28),
        depth: 5.3,
        ceiling: 2.62,
        half_opening: 0.62,
    },
];

impl Building {
    fn local(&self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.across), v.y, v.dot(self.across.cross(Vec3::Y)))
    }

    fn matrix(&self, ear: Vec3, right: Vec3, closed: f32) -> [Tap; PATHS] {
        std::array::from_fn(|i| {
            let side = if i % 2 == 0 { -1. } else { 1. };
            let edge = side * self.half_opening;
            let x = edge * 0.53;
            let y = 1.52;
            let z = -0.18;
            // Direct sound, fixed side panes and first reflections.
            let (source, mut strength, mut alpha) = match i / 2 {
                0 => (Vec3::new(x, y, z), 0.50, 0.70),
                1 => (
                    Vec3::new((edge + self.walls[i % 2]) * 0.5, y, z),
                    0.124,
                    0.115,
                ),
                2 => (Vec3::new(2. * self.walls.x - x, y, z), 0.22, 0.28),
                3 => (Vec3::new(2. * self.walls.y - x, y, z), 0.22, 0.28),
                4 => (Vec3::new(x, -y, z), 0.11, 0.185),
                5 => (Vec3::new(x, 2. * self.ceiling - y, z), 0.17, 0.31),
                _ => (Vec3::new(x, y, 2. * self.depth - z), 0.19, 0.225),
            };
            if i / 2 != 1 {
                strength *= 1. - 0.78 * closed;
                alpha *= 1. - 0.73 * closed;
            }
            let ray = source - ear;
            let d = ray.length().max(0.10);
            let pan = ray.dot(right) / d;
            let gain = strength / (1. + 0.73 * d);
            let delay = Vec2::new(d + 0.0875 * pan, d - 0.0875 * pan) * SAMPLES_PER_M;
            debug_assert!(delay.max_element() < (HISTORY - 1) as f32);
            Tap {
                delay,
                gain: Vec2::new((1. - 0.82 * pan).sqrt(), (1. + 0.82 * pan).sqrt()) * gain,
                alpha,
            }
        })
    }
}

pub(super) struct Room {
    history: Vec<[f32; 2]>,
    cursor: usize,
    taps: [Tap; PATHS],
    target: [Tap; PATHS],
    filters: [Vec2; PATHS],
    direct: f32,
    open: f32,
    pub closed: [f32; 3],
    pub across: Vec3,
    initialized: bool,
}

impl Default for Room {
    fn default() -> Self {
        Self {
            history: vec![[0.; 2]; HISTORY],
            cursor: 0,
            taps: default(),
            target: default(),
            filters: default(),
            direct: 0.,
            open: 0.,
            closed: [0.; 3],
            across: Vec3::X,
            initialized: false,
        }
    }
}

impl Room {
    pub fn locate(&mut self, ear: Vec3, yaw: f32) {
        let p = ear.xz();
        let inside = [garden::indoors(p), garden::cookhouse(p), garden::banya(p)];
        self.open = 1.;
        self.across = Vec3::X;
        for (i, room) in BUILDINGS.iter().enumerate() {
            let local = room.local(ear - room.door);
            let aside = (local.x.abs() - room.half_opening).max(0.);
            // Carry the indoor response just past an open threshold.
            if !inside[i] && !((-0.65..0.).contains(&local.z) && aside <= 0.65) {
                continue;
            }
            let closed = self.closed[i];
            let (sin, cos) = yaw.sin_cos();
            let right = room.local(Vec3::new(cos, 0., -sin));
            self.across = room.across;
            self.target = room.matrix(local, right, closed);
            let exit = ((0.42 - local.z - 0.68 * aside) / 1.07).clamp(0., 1.);
            self.open = if inside[i] {
                exit * (1. - closed)
            } else {
                exit.max(-local.z / 0.65).lerp(1., closed)
            };
            if !self.initialized || self.direct > 0.9999 {
                self.taps = self.target;
                self.filters = [Vec2::ZERO; PATHS];
            }
            break;
        }
        if !self.initialized {
            self.direct = self.open;
            self.initialized = true;
        }
    }

    pub fn process(&mut self, source: [f32; 2], outdoor: [f32; 2]) -> [f32; 2] {
        self.cursor = (self.cursor + 1) & (HISTORY - 1);
        self.history[self.cursor] = source;
        self.direct += (self.open - self.direct) * 0.0016;
        if self.direct > 0.9999 && self.open == 1. {
            return outdoor;
        }
        let mut wet = Vec2::ZERO;
        for i in 0..PATHS {
            let tap = &mut self.taps[i];
            let to = self.target[i];
            tap.gain += (to.gain - tap.gain) * 0.002;
            tap.delay += (to.delay - tap.delay) * 0.002;
            tap.alpha += (to.alpha - tap.alpha) * 0.002;
            let read = |delay: f32| {
                let j = self.cursor.wrapping_sub(delay as usize) & (HISTORY - 1);
                let a = self.history[j][i % 2];
                let b = self.history[j.wrapping_sub(1) & (HISTORY - 1)][i % 2];
                a + (b - a) * delay.fract()
            };
            let signal = Vec2::new(read(tap.delay.x), read(tap.delay.y));
            let filtered = &mut self.filters[i];
            *filtered += tap.alpha * (signal - *filtered);
            wet += *filtered * tap.gain;
        }
        (wet * (1. - self.direct).sqrt() + Vec2::from_array(outdoor) * self.direct.sqrt())
            .to_array()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn response(pos: Vec3, yaw: f32) -> Vec<[f32; 2]> {
        let mut room = Room::default();
        room.locate(pos, yaw);
        (0..HISTORY)
            .map(|i| room.process([if i == 0 { 1. } else { 0. }; 2], [0.; 2]))
            .collect()
    }
    #[test]
    fn early_reflections_and_head_rotation() {
        let pos = Vec3::new(0., 1.55, 0.);
        let front = response(pos, 0.);
        let left = response(pos, std::f32::consts::FRAC_PI_2);
        let right = response(pos, -std::f32::consts::FRAC_PI_2);
        for i in 0..HISTORY {
            assert!((front[i][0] - front[i][1]).abs() < 0.0001);
            assert!((left[i][0] - right[i][1]).abs() < 0.0001);
        }
        let first = |ch: usize| left.iter().position(|v| v[ch].abs() > 0.001).unwrap();
        assert!(first(1) + 7 < first(0));
        assert!(front[25 * RATE / 1000..].iter().any(|v| v[0] > 0.001));
        let near = response(Vec3::new(-2.87, 1.55, -1.62), 0.);
        assert_ne!(near, front);
        assert!(
            near.iter().map(|s| s[1] * s[1]).sum::<f32>()
                > near.iter().map(|s| s[0] * s[0]).sum::<f32>()
        );
    }
}
#[test]
fn closing_each_door_muffles_its_own_opening() {
    for (door, ear) in [
        (0, Vec3::new(0., 1.55, WINDOWS + 0.18)),
        (1, Vec3::new(-13.18, -0.49, -5.5)),
        (2, Vec3::new(6.68, 1.55, -3.72)),
    ] {
        let mut room = Room::default();
        room.locate(ear, 0.);
        let open = room.target;
        let direct = room.open;
        assert!(direct > 0.);
        room.closed = [1.; 3];
        room.closed[door] = 0.;
        room.locate(ear, 0.);
        assert_eq!(room.open, direct);
        assert_eq!(room.target[0].gain, open[0].gain);
        room.closed[door] = 1.;
        room.locate(ear, 0.);
        assert_eq!(room.open, 0.);
        assert!(room.target[0].gain.length() < open[0].gain.length() * 0.23);
        assert_eq!(room.target[2].gain, open[2].gain);
        // The active high-frequency filter must follow an already moving door.
        for _ in 0..4000 {
            room.process([0.; 2], [0.; 2]);
        }
        assert!(room.taps[0].alpha < open[0].alpha * 0.30);
        assert_eq!(room.taps[2].alpha, open[2].alpha);
    }
}

#[test]
fn no_rear_exit_and_no_room_effect_at_the_pier() {
    let mut room = Room::default();
    room.locate(Vec3::new(2.46, 1.55, BACK - 0.18), 0.);
    assert_eq!(room.open, 0.);
    room.locate(Vec3::new(-2.5, -3.55, -23.5), 0.);
    for _ in 0..7000 {
        room.process([0.; 2], [1.; 2]);
    }
    assert_eq!(room.process([0.; 2], [1.; 2]), [1.; 2]);
}
