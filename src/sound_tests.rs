use super::*;
use crate::walk::WINDOWS;

// Keep the regular test suite independent of a sound card. The optional
// hardware check opens the real output with the source muted throughout.
#[test]
fn bevy_player_tracks_the_listener() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()))
        .init_resource::<Walk>();
    let device = std::env::var_os("CHESNOV_AUDIO_DEVICE").is_some();
    if device {
        app.world_mut().resource_mut::<Walk>().muted = true;
        app.add_plugins((bevy::audio::AudioPlugin::default(), ForestSound));
    } else {
        app.init_asset::<Forest>()
            .add_systems(Startup, start)
            .add_systems(Update, listen);
    }
    let id = app
        .world_mut()
        .spawn(Window {
            focused: true,
            ..default()
        })
        .id();
    app.finish();
    app.cleanup();
    app.update();
    let world = app.world_mut();
    let (player, sink) = world
        .query::<(&AudioPlayer<Forest>, Option<&AudioSink>)>()
        .single(world)
        .unwrap();
    assert_eq!(sink.is_some(), device);
    let ears = world
        .resource::<Assets<Forest>>()
        .get(&player.0)
        .unwrap()
        .0
        .clone();
    assert_eq!(ears.audible.load(Relaxed), !device);
    world.resource_mut::<Walk>().light = Light::Dusk;
    world.get_mut::<Window>(id).unwrap().focused = false;
    app.update();
    assert!(ears.night.load(Relaxed));
    assert!(!ears.audible.load(Relaxed));
}

#[test]
fn four_distinct_day_calls_with_long_silences_and_owl_at_night() {
    let mut m = Mixer::new(Arc::default(), 36);
    m.ears.update(&Walk::default(), true);
    for _ in 0..16 {
        let mut heard = 0;
        for _ in 0..4 {
            let last = m.bird;
            m.wait = 0;
            m.stereo();
            assert!(m.bird < OWL && last != m.bird);
            heard |= 1 << m.bird;
            let gap = m.wait + 1 - CALLS[m.bird].len() / 2;
            assert!((26 * RATE..=62 * RATE).contains(&gap));
        }
        assert_eq!(heard, 15);
    }
    m.ears.update(
        &Walk {
            light: Light::Dusk,
            ..default()
        },
        true,
    );
    m.stereo();
    assert!(m.wait >= 6 * RATE);
    m.wait = 0;
    m.stereo();
    assert_eq!(m.bird, OWL);
    assert!((48 * RATE..=96 * RATE).contains(&(m.wait + 1 - CALLS[OWL].len() / 2)));
}

#[test]
fn room_is_quiet_and_background_and_mute_fade_to_silence() {
    let terrace = Walk {
        position: Vec2::new(0., -5.),
        ..default()
    };
    let room = Walk::default();
    let level = |walk: &Walk| {
        let mut m = Mixer::new(Arc::default(), 7);
        m.ears.update(walk, true);
        let rms =
            (m.by_ref().take(6 * RATE).map(|v| v * v).sum::<f32>() / (6 * RATE) as f32).sqrt();
        m.ears.update(walk, false);
        assert!(m.by_ref().skip(2 * RATE).take(1000).all(|s| s == 0.));
        m.ears.update(walk, true);
        assert!(m.by_ref().take(RATE).any(|s| s.abs() > 0.0001));
        m.ears.update(
            &Walk {
                muted: true,
                ..walk.clone()
            },
            true,
        );
        assert!(m.skip(2 * RATE).take(1000).all(|s| s == 0.));
        20. * rms.log10()
    };
    let outside = level(&terrace);
    let inside = level(&room);
    let door = level(&Walk {
        position: Vec2::new(0., WINDOWS),
        ..default()
    });
    println!("Forest RMS dBFS: room {inside:.1}, threshold {door:.1}, terrace {outside:.1}");
    assert!((-46. ..-29.).contains(&outside));
    assert!(inside < outside - 12. && inside < door && door < outside);
}

#[test]
fn stereo_loop_returns_to_the_sample_after_the_crossfade() {
    let track = Forest::default();
    track.0.update(&Walk::default(), true);
    let mut stream = track.decoder();
    stream.phase = LOOP + CROSS - 1;
    assert_eq!(stream.channels().get(), 2);
    assert_eq!(stream.sample_rate().get(), RATE as u32);
    for ch in [0, 1] {
        assert!((trees(stream.phase, ch) - sample(BED, 2 * (CROSS - 1) + ch)).abs() < 0.0001);
    }
    assert!(stream.next().is_some() && stream.next().is_some());
    assert_eq!(stream.phase, CROSS);
}

// Capture the exact stereo iterator fed to Bevy, without opening a device.
// Only the listening sampler shortens the rests between calls.
pub(crate) fn record(path: &str, cameras: &[Walk], sampler: bool) {
    let mut m = Mixer::new(Arc::default(), 23);
    let mut pcm = Vec::with_capacity(cameras.len() * RATE / 60 * 4);
    for (i, camera) in cameras.iter().enumerate() {
        m.ears.update(camera, i + 36 < cameras.len());
        if sampler && [5, 11, 17, 23, 33].contains(&(i / 60)) && i % 60 == 0 {
            m.wait = 0;
        }
        for value in m.by_ref().take(2 * RATE / 60) {
            assert!(value.abs() < 1.);
            pcm.extend_from_slice(&((value * 32767.).round() as i16).to_le_bytes());
        }
    }
    std::fs::write(path, pcm).unwrap();
}

#[test]
fn listen_through_the_door_and_check_the_night_transition() {
    let cameras: Vec<_> = (0..45 * 60)
        .map(|i| {
            let t = i as f32 / 60.;
            let ease = |from: f32, to: f32| {
                let a = ((t - from) / (to - from)).clamp(0., 1.);
                a * a * (3. - 2. * a)
            };
            Walk {
                position: Vec2::new(
                    -2.66 * (ease(6., 9.) - ease(11., 14.)),
                    4.34 - 5.67 * ease(0., 6.) - 3.87 * ease(14., 18.),
                ),
                yaw: 1.55 * ease(1., 3.) - 3.10 * ease(3., 7.) + 1.55 * ease(8., 11.),
                light: if i < 32 * 60 { Light::Day } else { Light::Dusk },
                ..default()
            }
        })
        .collect();
    record("target/forest-sampler.pcm", &cameras, true);
}
#[test]
fn footsteps_are_short_quiet_and_do_not_queue_while_muted() {
    let mut feet = Steps::default();
    for event in [2, 5, 6, 9, 10, 13, 14, 17, 18, 21] {
        let mut energy = 0.;
        for _ in 0..CONTACT {
            let mut frame = [0.; 2];
            feet.mix(event, true, &mut frame);
            for v in frame {
                assert!(v.abs() < 0.14);
                energy += v * v;
            }
        }
        assert!((0.08..0.9).contains(&energy), "energy {energy}");
        let mut frame = [0.; 2];
        feet.mix(event, true, &mut frame);
        assert_eq!(frame, [0.; 2]);
    }
    let mut frame = [0.; 2];
    feet.mix(24, false, &mut frame);
    for _ in 0..CONTACT {
        feet.mix(24, true, &mut frame);
    }
    assert_eq!(frame, [0.; 2]);
}
