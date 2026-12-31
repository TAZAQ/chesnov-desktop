//! Two outside channels × two ears. Each channel enters through a half
//! of the opening and a quieter pane. Mirror the opening in the five
//! interior surfaces for first-order reflections, in metres.
use super::RATE;
use crate::walk::{BACK, HALF_WIDTH, OPENING, WINDOWS};
use bevy::prelude::*;

const HISTORY: usize = 2048;
const PATHS: usize = 16;
const SAMPLES_PER_M: f32 = RATE as f32 / 343.;

#[derive(Default, Clone, Copy)]
struct Tap {
    delay: Vec2,
    gain: Vec2,
    alpha: f32,
}

fn matrix(ear: Vec3, yaw: f32) -> [Tap; PATHS] {
    let (sin, cos) = yaw.sin_cos();
    let right = Vec3::new(cos, 0., -sin);
    std::array::from_fn(|i| {
        let side = if i % 2 == 0 { -1. } else { 1. };
        let x = side * OPENING * 0.53;
        let y = 1.52;
        let z = WINDOWS - 0.18;
        // Image position, transmission, high-frequency absorption.
        let (source, strength, alpha) = match i / 2 {
            0 => (Vec3::new(x, y, z), 0.50, 0.70),
            1 => (
                Vec3::new(side * (OPENING + HALF_WIDTH) * 0.5, y, z),
                0.124,
                0.115,
            ),
            2 => (Vec3::new(-2. * HALF_WIDTH - x, y, z), 0.22, 0.28),
            3 => (Vec3::new(2. * HALF_WIDTH - x, y, z), 0.22, 0.28),
            4 => (Vec3::new(x, -y, z), 0.11, 0.185),
            5 => (Vec3::new(x, 7. - y, z), 0.17, 0.31),
            6 => (Vec3::new(x, y, 2. * BACK - z), 0.19, 0.225),
            _ => {
                let exposure = ((ear.x - 0.64) / 1.5).clamp(0., 1.);
                (
                    Vec3::new(crate::garden::DOOR + side * 0.32, y, BACK + 0.29),
                    0.38 * exposure,
                    0.64,
                )
            }
        };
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

pub(super) struct Room {
    history: Vec<[f32; 2]>,
    cursor: usize,
    taps: [Tap; PATHS],
    target: [Tap; PATHS],
    filters: [Vec2; PATHS],
    direct: f32,
    open: f32,
    pub closed: [f32; 4],
    shelter: f32,
    shelter_target: f32,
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
            closed: [0.; 4],
            shelter: 0.,
            shelter_target: 0.,
            initialized: false,
        }
    }
}

impl Room {
    pub fn locate(&mut self, ear: Vec3, yaw: f32) {
        // Outside, mirror taps carry no energy. Clamp their geometry to
        // the room so a walk into the woods cannot overrun the delay line.
        self.target = matrix(
            ear.clamp(
                Vec3::new(-HALF_WIDTH, 0., WINDOWS - 1.),
                Vec3::new(HALF_WIDTH, 3.5, BACK + 1.),
            ),
            yaw,
        );
        // The middle opening couples to the terrace. Side panes remain
        // closed even when standing directly in front of the glass.
        let side = (ear.x.abs() - OPENING).max(0.);
        self.open = ((WINDOWS + 0.42 - ear.z - side * 0.68) / 1.07).clamp(0., 1.);
        self.open = self.open.max(((WINDOWS - ear.z) / 0.65).clamp(0., 1.));
        let rear = (ear.x - crate::garden::DOOR).abs();
        self.open = self
            .open
            .max(((ear.z - BACK + 0.53 - rear * 0.5) / 1.04).clamp(0., 1.));
        if ear.x < -HALF_WIDTH || ear.x > crate::garden::east_wall(ear.z) || ear.z > BACK + 0.51 {
            self.open = 1.;
        }
        // The small cabins have no openings into the main house. Fade the
        // outdoor stereo bed with distance from their own open doorway.
        self.shelter_target = if crate::garden::cookhouse(ear.xz()) {
            0.72 - 0.60 * (1. - self.closed[2]) / (1. + ear.xz().distance(Vec2::new(-13.07, -5.50)))
        } else if crate::garden::banya(ear.xz()) {
            0.81 - 0.69 * (1. - self.closed[3]) / (1. + ear.xz().distance(Vec2::new(6.57, -3.72)))
        } else {
            0.
        };
        if crate::garden::indoors(ear.xz()) {
            self.open *= 1. - self.closed[usize::from(ear.z < (BACK + WINDOWS) * 0.5)];
            for (i, tap) in self.target.iter_mut().enumerate() {
                if i / 2 == 1 {
                    continue;
                } // the fixed side panes are always closed
                let t = self.closed[usize::from(i / 2 != 7)];
                tap.gain *= 1. - 0.78 * t;
                tap.alpha *= 1. - 0.73 * t;
            }
        }
        if !self.initialized {
            self.taps = self.target;
            self.direct = self.open;
            self.shelter = self.shelter_target;
            self.initialized = true;
        }
    }

    pub fn process(&mut self, source: [f32; 2], outdoor: [f32; 2]) -> [f32; 2] {
        self.cursor = (self.cursor + 1) & (HISTORY - 1);
        self.history[self.cursor] = source;
        self.direct += (self.open - self.direct) * 0.0016;
        self.shelter += (self.shelter_target - self.shelter) * 0.0012;
        if self.direct > 0.9999 && self.open == 1. {
            self.taps = self.target;
            self.filters = [Vec2::ZERO; PATHS];
            return outdoor.map(|s| s * (1. - self.shelter));
        }
        let mut wet = Vec2::ZERO;
        for i in 0..PATHS {
            let tap = &mut self.taps[i];
            let to = self.target[i];
            tap.gain += (to.gain - tap.gain) * 0.002;
            tap.delay += (to.delay - tap.delay) * 0.002;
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
    #[test]
    fn each_annex_has_its_own_exterior_door() {
        for (i, p) in [
            (2, Vec3::new(-13.37, -0.48, -5.50)),
            (3, Vec3::new(6.86, 1.56, -3.72)),
        ] {
            let level = |door| {
                let mut room = Room::default();
                room.closed[door] = 1.;
                room.locate(p, 0.);
                room.process([1.; 2], [1.; 2])[0]
            };
            assert!(level(i) < level(5 - i) * 0.5);
        }
    }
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
    for (door, ear, direct, other) in [
        (0, Vec3::new(crate::garden::DOOR, 1.55, BACK - 0.18), 14, 0),
        (1, Vec3::new(0., 1.55, WINDOWS + 0.18), 0, 14),
    ] {
        let mut room = Room::default();
        room.locate(ear, 0.);
        let open = room.target;
        assert!(room.open > 0.);
        room.closed[door] = 1.;
        room.locate(ear, 0.);
        assert_eq!(room.open, 0.);
        assert!(room.target[direct].gain.length() < open[direct].gain.length() * 0.23);
        assert!(room.target[direct].alpha < open[direct].alpha);
        assert_eq!(room.target[other].gain, open[other].gain);
        assert_eq!(room.target[2].gain, open[2].gain);
    }
}
