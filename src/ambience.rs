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
    closed: [AtomicU32; 3],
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
const FOREST_GAIN: f32 = 0.232;

fn bird_map() -> [[Vec3; 4]; CALLS.len()] {
    let mut rows = include_str!("../assets/birds.csv")
        .trim_start_matches('\u{feff}')
        .lines();
    assert_eq!(rows.next(), Some("bird,point,x,y,z"));
    // The map follows the PCM order. Parse it once when the mixer starts.
    let points = ["blackbird", "tit", "chaffinch", "cuckoo", "owl"].map(|bird| {
        std::array::from_fn(|i| {
            let mut fields = rows.next().expect("missing perch").split(',');
            assert_eq!(fields.next(), Some(bird));
            assert_eq!(
                fields.next().and_then(|v| v.parse::<usize>().ok()),
                Some(i + 1)
            );
            let p = Vec3::from_array(std::array::from_fn(|_| {
                fields
                    .next()
                    .expect("missing coordinate")
                    .parse()
                    .expect("invalid coordinate")
            }));
            assert!(p.is_finite() && fields.next().is_none());
            p
        })
    });
    assert!(rows.next().is_none());
    points
}

fn perch(points: &[Vec3; 4], ear: Vec3) -> Vec3 {
    *points
        .iter()
        .min_by(|a, b| a.distance_squared(ear).total_cmp(&b.distance_squared(ear)))
        .unwrap()
}

// The room routes sound through its openings and applies head rotation itself.
// Outside, project directly onto the listener's right axis.
fn bird_field(ray: Vec3, yaw: f32, across: Vec3) -> (f32, f32, f32) {
    let (sin, cos) = yaw.sin_cos();
    let distance = ray.length();
    let side = ray * (0.52 / distance.max(1.));
    let gain = 1. / (1. + 0.011 * (distance - 7.).max(0.));
    (side.dot(across), side.dot(Vec3::new(cos, 0., -sin)), gain)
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

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    #[default]
    Wood,
    Tile,
    Sand,
    Grass,
    Stone,
}

use Surface::*;
const SURFACES: [Surface; 5] = [Wood, Tile, Sand, Grass, Stone];

// Each raw recording contains five faded, 350 ms contacts.
const CONTACT: usize = 8400;
const STEPS: [&[u8; CONTACT * 2 * 5]; 2] = [
    include_bytes!("../assets/audio/stone.pcm"),
    include_bytes!("../assets/audio/grass.pcm"),
];
// Publish the surface, shoes and step number in a single atomic write.
fn contact_word(f: Footfall) -> u32 {
    (u32::from(f.number) << 9) | (u32::from(f.barefoot) << 8) | f.surface as u32
}

#[derive(Default)]
struct Steps {
    surface: Surface,
    volume: f32,
    displacement: f32,
    velocity: f32,
    pan: f32,
    last: u32,
    variant: usize,
    offset: usize,
    remaining: usize,
}
impl Steps {
    fn contact(&mut self) -> f32 {
        let soft = matches!(self.surface, Grass | Sand);
        let x = sample(STEPS[usize::from(soft)], self.offset);
        match self.surface {
            Stone | Grass => x,
            Sand => {
                // Bring out the grain in the soft recording.
                self.displacement += 0.25 * (x - self.displacement);
                0.80 * x + 0.42 * (x - self.displacement)
            }
            Wood | Tile => {
                // The same shock excites a low plank mode or a short, bright tile ring.
                let (rate, damping, dry, wet) = if self.surface == Wood {
                    (0.07, 0.20, 0.32, 1.05)
                } else {
                    (0.65, 0.12, 0.42, 0.39)
                };
                self.velocity += rate * (x - self.displacement - damping * self.velocity);
                self.displacement += rate * self.velocity;
                dry * x + wet * self.displacement
            }
        }
    }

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
            self.surface = SURFACES[(serial & 255) as usize];
            self.volume = if serial & 256 == 0 { 1. } else { 0.20 };
            self.displacement = 0.;
            self.velocity = 0.;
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
            let dry = self.contact() * self.volume;
            frame[0] += dry * (1. - self.pan);
            frame[1] += dry * (1. + self.pan);
            self.offset += 1;
            self.remaining -= 1;
        }
    }
}
struct Mixer {
    steps: Steps,
    ears: Arc<Listener>,
    seed: u32,
    phase: usize,
    wait: usize,
    order: [usize; 4],
    remaining: usize,
    bird: usize,
    cursor: usize,
    points: [[Vec3; 4]; CALLS.len()],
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
            seed,
            phase: 0,
            wait: 8 * RATE,
            order: [0, 1, 2, 3],
            remaining: 0,
            bird: OWL,
            cursor: CALLS[OWL].len() / 2,
            points: bird_map(),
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
        self.perch = perch(&self.points[self.bird], self.ears.position());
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
                let (world, pan, gain) =
                    bird_field(self.perch - self.ears.position(), yaw, self.room.across);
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
