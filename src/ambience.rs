//! A single Bevy source mixes the continuous forest and occasional calls on
//! the audio thread, even while the renderer is waiting for input.
use crate::{
    Walk,
    walk::{Footfall, Light},
};
#[path = "acoustics.rs"]
mod acoustics;
#[cfg(test)]
#[path = "sound_tests.rs"]
pub(super) mod tests;
use bevy::{
    audio::{AddAudioSource, ChannelCount, Decodable, SampleRate, Source},
    prelude::*,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub struct ForestSound;
impl Plugin for ForestSound {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<Forest>()
            .add_systems(Startup, start)
            .add_systems(Update, listen.after(crate::input));
    }
}

#[derive(Default)]
struct Listener {
    audible: AtomicBool,
    x: AtomicU32,
    y: AtomicU32,
    z: AtomicU32,
    yaw: AtomicU32,
    closed: [AtomicU32; 4],
    steam: AtomicU32,
    night: AtomicBool,
    footfall: AtomicU32,
}

impl Listener {
    fn position(&self) -> Vec3 {
        let read = |v: &AtomicU32| f32::from_bits(v.load(Relaxed));
        Vec3::new(read(&self.x), read(&self.y), read(&self.z))
    }

    fn update(&self, walk: &Walk, focused: bool) {
        let ear = walk.camera();
        self.x.store(ear.translation.x.to_bits(), Relaxed);
        self.y.store(ear.translation.y.to_bits(), Relaxed);
        self.z.store(ear.translation.z.to_bits(), Relaxed);
        let yaw = if walk.focus > 0. {
            ear.rotation.to_euler(EulerRot::YXZ).0
        } else {
            walk.yaw
        };
        self.yaw.store(yaw.to_bits(), Relaxed);
        self.footfall.store(contact_word(walk.footfall), Relaxed);
        self.steam.store(walk.steam.to_bits(), Relaxed);
        self.night.store(walk.light == Light::Dusk, Relaxed);
        self.audible.store(focused && !walk.muted, Relaxed);
    }
}

#[derive(Asset, TypePath, Default)]
struct Forest(Arc<Listener>);

fn start(mut commands: Commands, mut sounds: ResMut<Assets<Forest>>) {
    commands.spawn(AudioPlayer(sounds.add(Forest::default())));
}

fn listen(
    home: Option<Res<crate::home::Home>>,
    walk: Res<Walk>,
    window: Single<&Window>,
    player: Single<&AudioPlayer<Forest>>,
    sounds: Res<Assets<Forest>>,
) {
    if let Some(track) = sounds.get(&player.0) {
        if let Some(home) = home {
            for (tap, closed) in track.0.closed.iter().zip(home.closed()) {
                tap.store(closed.to_bits(), Relaxed);
            }
        }
        track.0.update(&walk, window.focused);
    }
}

impl Decodable for Forest {
    type Decoder = Mixer;
    fn decoder(&self) -> Mixer {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos();
        Mixer::new(self.0.clone(), seed)
    }
}

// 24 kHz little-endian PCM. Stereo canopy, mono birds. No file I/O, locks
// or heap allocation in the callback.
const RATE: usize = 24_000;
const BED: &[u8] = include_bytes!("../assets/audio/bed.pcm");
const CROSS: usize = 2 * RATE;
const LOOP: usize = BED.len() / 4 - CROSS;
const CALLS: [&[u8]; 5] = [
    include_bytes!("../assets/audio/blackbird.pcm"),
    include_bytes!("../assets/audio/tit.pcm"),
    include_bytes!("../assets/audio/chaffinch.pcm"),
    include_bytes!("../assets/audio/cuckoo.pcm"),
    include_bytes!("../assets/audio/owl.pcm"),
];
const OWL: usize = 4;
const FOREST_GAIN: f32 = 0.29 * 0.8;

// In CALLS order, at actual trunks in trees.glb and lake-{trail,shore}.glb.
// Each row runs from the cottage past the clearing and switchbacks to the bay.
const PERCHES: [[Vec3; 4]; CALLS.len()] = [
    [
        Vec3::new(-8.28, 3.2, 0.15),
        Vec3::new(5.30, 3.8, -16.95),
        Vec3::new(-5.53, 2.7, -28.81),
        Vec3::new(-9.24, -1.3, -47.26),
    ],
    [
        Vec3::new(7.30, 3.1, -0.20),
        Vec3::new(-6.29, 3.5, -16.78),
        Vec3::new(6.42, 2.7, -31.98),
        Vec3::new(8.56, -0.5, -41.24),
    ],
    [
        Vec3::new(-8.27, 4.1, 9.11),
        Vec3::new(3.09, 3.9, -19.08),
        Vec3::new(4.57, 2.1, -37.4),
        Vec3::new(-6.43, -1.2, -43.45),
    ],
    [
        Vec3::new(8.28, 5.2, 10.16),
        Vec3::new(-8.26, 5.9, -18.56),
        Vec3::new(-8.26, 4.1, -32.33),
        Vec3::new(14.54, 0.7, -46.84),
    ],
    [
        Vec3::new(8.05, 5.7, 2.71),
        Vec3::new(1.28, 5.5, -14.48),
        Vec3::new(-5.68, 3.1, -35.09),
        Vec3::new(-10.65, 1.8, -42.29),
    ],
];

fn perch(bird: usize, ear: Vec3) -> Vec3 {
    PERCHES[bird]
        .into_iter()
        .min_by(|a, b| a.distance_squared(ear).total_cmp(&b.distance_squared(ear)))
        .unwrap()
}

// The room routes sound through its openings and applies head rotation itself.
// Outside, project directly onto the listener's right axis.
fn bird_field(ray: Vec3, yaw: f32) -> (f32, f32, f32) {
    let (sin, cos) = yaw.sin_cos();
    let distance = ray.length();
    let side = ray * (0.52 / distance.max(1.));
    let gain = 1. / (1. + 0.011 * (distance - 7.).max(0.));
    (side.x, side.dot(Vec3::new(cos, 0., -sin)), gain)
}

fn sample(buf: &[u8], i: usize) -> f32 {
    f32::from(i16::from_le_bytes([buf[2 * i], buf[2 * i + 1]])) / 32768.
}

fn trees(t: usize, ch: usize) -> f32 {
    let a = sample(BED, t * 2 + ch);
    if t < LOOP {
        return a;
    }
    let b = sample(BED, (t - LOOP) * 2 + ch);
    let angle = std::f32::consts::FRAC_PI_2 * (t - LOOP) as f32 / CROSS as f32;
    a * angle.cos() + b * angle.sin()
}

// Five separate, short, faded contacts on each surface. Time between
// attacks at 1.96 m/s exceeds the length of one sample.
const CONTACT: usize = 8400;
const STEPS: [&[u8; CONTACT * 2 * 5]; 2] = [
    include_bytes!("../assets/audio/stone.pcm"),
    include_bytes!("../assets/audio/grass.pcm"),
];
// Publish both surface weights and the shoe state with the same sequence
// number. A new contact needs just one atomic write, never a partial update.
fn contact_word(f: Footfall) -> u32 {
    (u32::from(f.number) << 9) | (u32::from(f.barefoot) << 8) | u32::from(f.grass)
}

#[derive(Default)]
struct Steps {
    gains: [f32; 2],
    pan: f32,
    last: u32,
    variant: usize,
    offset: usize,
    remaining: usize,
}
impl Steps {
    fn mix(&mut self, serial: u32, audible: bool, frame: &mut [f32; 2]) {
        if !audible {
            self.remaining = 0;
            self.last = serial;
            return;
        }
        if serial != self.last {
            self.last = serial;
            if serial == 0 {
                self.remaining = 0;
                return;
            }
            let number = serial >> 9;
            let grass = (serial & 255) as f32 / 255.;
            let volume = if serial & 256 == 0 { 1. } else { 0.20 };
            self.gains = [(1. - grass).sqrt() * volume, grass.sqrt() * volume];
            self.pan = if number.is_multiple_of(2) {
                0.08
            } else {
                -0.08
            };
            self.variant = (self.variant + 1 + (number as usize / 4) % 4) % 5;
            self.offset = self.variant * CONTACT;
            self.remaining = CONTACT;
        }
        if self.remaining > 0 {
            let dry = sample(STEPS[0], self.offset) * self.gains[0]
                + sample(STEPS[1], self.offset) * self.gains[1];
            frame[0] += dry * (1. - self.pan);
            frame[1] += dry * (1. + self.pan);
            self.offset += 1;
            self.remaining -= 1;
        }
    }
}
// A band of noise decaying on the sample clock. Its independent seed
// keeps a trip to the sauna from changing the next birdsong.
#[derive(Default)]
struct Hiss {
    seed: u32,
    fast: f32,
    slow: f32,
    gain: f32,
    target: f32,
    pan: f32,
    remaining: f32,
    envelope: f32,
}

impl Hiss {
    fn locate(&mut self, ear: Vec3, yaw: f32, remaining: f32) {
        if remaining > self.remaining {
            self.envelope = 0.15 * (-1.6 * (crate::sauna::DURATION - remaining)).exp();
        }
        self.remaining = remaining;
        if remaining <= 0. {
            self.target = 0.;
            return;
        }
        let delta = crate::sauna::STONES - ear;
        self.pan = bird_field(delta, yaw).1;
        self.target = self.envelope * ((4.7 - delta.length()) / 3.).clamp(0., 1.);
        self.envelope *= (-1.6 * 120. / RATE as f32).exp();
    }
    fn mix(&mut self, frame: &mut [f32; 2]) {
        if self.target == 0. && self.gain < 1e-5 {
            return;
        }
        self.gain += (self.target - self.gain) * 0.004;
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = (self.seed >> 8) as f32 / 8_388_608. - 1.;
        self.fast += 0.64 * (noise - self.fast);
        self.slow += 0.17 * (noise - self.slow);
        let s = (self.fast - self.slow) * self.gain;
        frame[0] += s * (1. - self.pan);
        frame[1] += s * (1. + self.pan);
    }
}

struct Mixer {
    steps: Steps,
    hiss: Hiss,
    ears: Arc<Listener>,
    seed: u32,
    phase: usize,
    wait: usize,
    order: [usize; 4],
    remaining: usize,
    bird: usize,
    cursor: usize,
    perch: Vec3,
    gain: f32,
    pan: f32,
    night: bool,
    level: f32,
    voice: f32,
    world_pan: f32,
    room: acoustics::Room,
    right: Option<f32>,
}

impl Mixer {
    fn new(ears: Arc<Listener>, seed: u32) -> Self {
        Self {
            ears,
            steps: default(),
            hiss: default(),
            seed,
            phase: 0,
            wait: 8 * RATE,
            order: [0, 1, 2, 3],
            remaining: 0,
            bird: OWL,
            cursor: CALLS[OWL].len() / 2,
            perch: Vec3::ZERO,
            gain: 1.,
            pan: 0.,
            night: false,
            level: 0.,
            voice: 0.,
            world_pan: 0.,
            room: default(),
            right: None,
        }
    }

    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / 16_777_216.
    }

    fn call(&mut self) {
        if self.night {
            self.bird = OWL;
        } else {
            // Draw without replacement. Never repeat at the bag boundary.
            if self.remaining == 0 {
                self.remaining = 4
            }
            let mut j = (self.random() * self.remaining as f32) as usize;
            if self.remaining == 4 && self.order[j] == self.bird {
                j = (j + 1) % 4;
            }
            self.remaining -= 1;
            self.order.swap(j, self.remaining);
            self.bird = self.order[self.remaining];
        }
        self.cursor = 0;
        self.perch = perch(self.bird, self.ears.position());
        self.voice = 0.;
        let seconds = if self.night {
            48. + 48. * self.random()
        } else {
            26. + 36. * self.random()
        };
        self.wait = CALLS[self.bird].len() / 2 + (seconds * RATE as f32) as usize;
    }

    fn stereo(&mut self) -> [f32; 2] {
        let playing = self.ears.audible.load(Relaxed);
        let step = self.ears.footfall.load(Relaxed);
        if !playing && self.level < 0.00001 {
            self.steps.last = step;
            self.steps.remaining = 0;
            self.hiss = default();
            self.level = 0.;
            return [0.; 2];
        }
        let night = self.ears.night.load(Relaxed);
        if night != self.night {
            self.night = night;
            self.wait = (7. + 4. * self.random()) as usize * RATE;
        }
        if self.wait == 0 {
            self.call();
        }
        self.wait -= 1;

        // Smooth changes on the sample clock, independently of the frame cap.
        if self.phase.is_multiple_of(120) {
            let read = |v: &AtomicU32| f32::from_bits(v.load(Relaxed));
            let ear = self.ears.position();
            self.room.closed = self.ears.closed.each_ref().map(read);
            self.room.locate(ear, read(&self.ears.yaw));
            self.hiss
                .locate(ear, read(&self.ears.yaw), read(&self.ears.steam));
        }
        let master = if !playing {
            0.
        } else if night {
            0.71
        } else {
            1.
        };
        self.level += (master - self.level) * 0.00055;
        let mut song = 0.;
        let clip = CALLS[self.bird];
        if self.cursor < clip.len() / 2 {
            let target = if night == (self.bird == OWL) { 1. } else { 0. };
            self.voice += (target - self.voice) * 0.00063;
            if self.cursor.is_multiple_of(120) {
                let yaw = f32::from_bits(self.ears.yaw.load(Relaxed));
                let (world, pan, gain) = bird_field(self.perch - self.ears.position(), yaw);
                let smooth = if self.cursor == 0 { 1. } else { 0.18 };
                self.world_pan += (world - self.world_pan) * smooth;
                self.pan += (pan - self.pan) * smooth;
                self.gain += (gain - self.gain) * smooth;
            }
            song = sample(clip, self.cursor) * self.voice * self.gain;
            self.cursor += 1;
        }
        let bed = [0, 1].map(|ch| FOREST_GAIN * trees(self.phase, ch));
        let mix = |pan: f32| {
            [
                bed[0] + 0.23 * song * (1. - pan),
                bed[1] + 0.23 * song * (1. + pan),
            ]
        };
        let mut frame = self.room.process(mix(self.world_pan), mix(self.pan));
        self.steps.mix(step, playing, &mut frame);
        self.hiss.mix(&mut frame);
        let frame = frame.map(|s| s * self.level);
        self.phase += 1;
        if self.phase == LOOP + CROSS {
            self.phase = CROSS;
        }
        frame
    }
}

impl Iterator for Mixer {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if let Some(r) = self.right.take() {
            return Some(r);
        }
        let [l, r] = self.stereo();
        self.right = Some(r);
        Some(l)
    }
}
impl Source for Mixer {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> ChannelCount {
        ChannelCount::new(2).expect("stereo")
    }
    fn sample_rate(&self) -> SampleRate {
        SampleRate::new(RATE as u32).expect("positive PCM rate")
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
