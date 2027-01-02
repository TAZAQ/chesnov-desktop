mod costs;
mod stability;
mod timings;
use super::*;
use bevy::{
    app::PluginsState,
    camera::RenderTarget,
    render::{
        render_resource::{TextureFormat, TextureUsages},
        view::screenshot::{Screenshot, ScreenshotCaptured},
    },
    window::ExitCondition,
    winit::WinitPlugin,
};
use std::time::{Duration, Instant};

#[test]
fn opening_waits_for_both_scenes_and_can_be_skipped() {
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(walk::begin())
        .add_systems(Update, walk::opening);
    app.world_mut().spawn(Window {
        focused: true,
        ..default()
    });
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(1. / 60.));
    app.update();
    assert_eq!(app.world().resource::<Walk>().opening, Some(0.));
    app.init_resource::<scene::Bulb>();
    for _ in 0..90 {
        app.update();
    }
    let wait = app.world().resource::<Walk>();
    assert!(wait.pitch > 1.3 && wait.opening.unwrap() < 0.5);
    app.insert_resource(scene::ForestReady);
    for _ in 0..260 {
        app.update();
    }
    let awake = app.world().resource::<Walk>();
    assert!(awake.opening.is_none());
    let end = awake.camera();
    app.insert_resource(walk::begin());
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Space);
    app.update();
    assert_eq!(end, app.world().resource::<Walk>().camera());
}

#[test]
fn idle_input_and_focus_drive_the_actual_pacing_system() {
    use bevy::winit::WinitSettings;
    use pacing::Mode::*;
    let mut app = App::new();
    app.init_resource::<Walk>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<Time>()
        .init_resource::<Time<Real>>()
        .init_resource::<scene::Bulb>()
        .init_resource::<WinitSettings>()
        .add_systems(Update, (input, pacing::adapt).chain());
    let id = app
        .world_mut()
        .spawn(Window {
            focused: true,
            visible: false,
            ..default()
        })
        .id();
    let check = |app: &mut App, millis, mode| {
        let dt = Duration::from_millis(millis);
        app.world_mut().resource_mut::<Time<Real>>().advance_by(dt);
        app.world_mut().resource_mut::<Time>().advance_by(dt);
        app.update();
        let focused = app.world().get::<Window>(id).unwrap().focused;
        assert_eq!(
            app.world().resource::<WinitSettings>().update_mode(focused),
            pacing::settings(mode).update_mode(focused)
        );
    };
    check(&mut app, 0, Active);
    check(&mut app, 700, Still);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    check(&mut app, 50, Active);
    app.world_mut().get_mut::<Window>(id).unwrap().focused = false;
    check(&mut app, 16, Asleep);
    let before = app.world().resource::<Walk>().position;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyW);
    app.world_mut().get_mut::<Window>(id).unwrap().focused = true;
    check(&mut app, 5000, Active);
    assert_eq!(before, app.world().resource::<Walk>().position);
    check(&mut app, 700, Still);
}

#[test]
fn input_only_moves_and_grabs_the_cursor_when_focused() {
    let mut app = App::new();
    app.init_resource::<Walk>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<Time>()
        .add_systems(Update, input);
    let world = app.world_mut();
    let id = world
        .spawn(Window {
            focused: true,
            ..default()
        })
        .id();
    world
        .resource_mut::<Time>()
        .advance_by(Duration::from_millis(50));
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyW);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F1);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::F11);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyT);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyB);
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyM);
    world
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Right);
    app.update();
    let position = app.world().resource::<Walk>().position;
    assert!(!app.world().resource::<Walk>().wind);
    assert!(!app.world().resource::<Walk>().hud);
    assert!(app.world().resource::<Walk>().muted);
    assert_eq!(app.world().resource::<Walk>().light, walk::Light::Sunset);
    let distance = Walk::default().position.y - position.y;
    assert!(distance > 0.);
    for shift in [KeyCode::ShiftLeft, KeyCode::ShiftRight] {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.clear();
        keys.press(shift);
        app.update();
        let sprint = app.world().resource::<Walk>().position;
        assert!((position.y - sprint.y - distance * 1.8).abs() < 1e-5);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(shift);
        app.world_mut().resource_mut::<Walk>().position = position;
    }
    assert!(!app.world().get::<CursorOptions>(id).unwrap().visible);
    assert_eq!(
        app.world().get::<Window>(id).unwrap().mode,
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    );
    app.world_mut().get_mut::<Window>(id).unwrap().focused = false;
    app.update();
    assert_eq!(app.world().resource::<Walk>().position, position);
    assert!(!app.world().resource::<Walk>().wind);
    let cursor = app.world().get::<CursorOptions>(id).unwrap();
    assert!(cursor.visible);
    assert_eq!(cursor.grab_mode, CursorGrabMode::None);
    app.world_mut().get_mut::<Window>(id).unwrap().focused = true;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyR);
    app.update();
    let walk = app.world().resource::<Walk>();
    assert!(walk.hud && !walk.lit && walk.wind && walk.muted);
    assert_eq!(walk.light, walk::Light::Day);
    assert_eq!(walk.position, Walk::default().position);
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.reset_all();
    keys.press(KeyCode::F11);
    app.update();
    assert_eq!(
        app.world().get::<Window>(id).unwrap().mode,
        WindowMode::Windowed
    );
}

// Keep the offscreen camera, input coordinates and benchmarks at one resolution.
pub(crate) const SIZE: UVec2 = UVec2::new(3440, 1440);
const PILOT: UVec2 = UVec2::new(SIZE.x / 2, SIZE.y / 2);

pub(crate) fn window() -> Window {
    Window {
        focused: true,
        resolution: SIZE.into(),
        ..default()
    }
}

// Only scouting shots can run smaller. Measurements always use SIZE.
fn preview_size() -> UVec2 {
    if std::env::var("CHESNOV_PILOT").as_deref() == Ok("1") {
        PILOT
    } else {
        SIZE
    }
}

fn preview_light() -> walk::Light {
    match std::env::var("CHESNOV_LIGHT").as_deref() {
        Ok("dawn") => walk::Light::Dawn,
        Err(_) | Ok("day") => walk::Light::Day,
        Ok("sunset") => walk::Light::Sunset,
        Ok("dusk") => walk::Light::Dusk,
        _ => panic!("CHESNOV_LIGHT expects dawn, day, sunset or dusk"),
    }
}

#[test]
#[ignore = "take selected stills without recompiling camera positions"]
fn peek_views() {
    if std::env::var("CHESNOV_WATCH").as_deref() == Ok("1") {
        watch_views();
        return;
    }
    // Standing position (x, z) and look-at point (x, y, z), in metres.
    let views: Vec<[f32; 5]> = match std::env::var("CHESNOV_VIEWS") {
        Ok(json) => serde_json::from_str(&json).expect("expected [[x,z,tx,ty,tz], ...]"),
        Err(_) => vec![[0., -3.1, 0., 1.1, -13.]],
    };
    assert!(!views.is_empty(), "at least one view is required");
    let size = preview_size();
    let (mut app, handle) = loaded_profile(None, size);
    app.world_mut().resource_mut::<Walk>().light = preview_light();
    capture_views(&mut app, &handle, size, views);
}

#[test]
#[ignore = "check the pine crown shadow on the sand beside the lower stairs"]
fn check_pine_shadows() {
    use bevy::{
        gltf::{GltfMaterialName, GltfMeshName},
        light::NotShadowCaster,
    };
    use image::GenericImageView;

    let (mut app, handle) = loaded_offscreen();
    let world = app.world_mut();
    let (mut flat, mut near, mut far) = (0, 0, 0);
    for (mesh, material, transform, skipped) in world
        .query::<(
            &GltfMeshName,
            &GltfMaterialName,
            &GlobalTransform,
            Has<NotShadowCaster>,
        )>()
        .iter(world)
    {
        if mesh.starts_with("Far spruce ") {
            assert!(skipped, "flat background tree casts a shadow");
            flat += 1;
        } else if material.0 == "Distant needles" {
            let root = transform.translation().xz();
            if root.length() > 35. {
                assert!(skipped, "distant crown casts a shadow at {root}");
            }
            if skipped {
                far += 1;
            } else {
                near += 1;
            }
        }
    }
    println!("Pine crowns: {near} casting, {far} skipped, {flat} flat meshes");
    assert!(flat > 0 && near > 0 && far > near);

    let mut walk = world.resource_mut::<Walk>();
    walk.wind = false;
    walk.hud = false;
    walk.position = Vec2::new(-9.05, -8.85);
    let delta = Vec3::new(-7.7, -4.4, -10.35) - walk.camera().translation;
    walk.yaw = (-delta.x).atan2(-delta.z);
    walk.pitch = delta.y.atan2(delta.xz().length());
    for _ in 0..16 {
        app.update();
    }
    let frame = snapshot(&mut app, &handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8();
    // Sample sunlit sand and the crown to the left of the trunk at the same depth.
    let green = |x: u32| {
        let patch = image::imageops::crop_imm(&frame, SIZE.x * x / 100, SIZE.y / 2, 128, 128);
        patch.pixels().map(|(_, _, p)| u32::from(p[1])).sum::<u32>() / (128 * 128)
    };
    let (sun, crown) = (green(41), green(60));
    println!("Sand {sun}, pine crown {crown}");
    assert!(sun > crown + 35, "sand {sun}, pine crown {crown}");

    // At low angles trees beyond the buildings shade the beach too.
    use walk::Light::{Dawn, Day, Sunset};
    for light in [Dawn, Sunset, Day] {
        app.world_mut().resource_mut::<Walk>().light = light;
        app.update();
        let world = app.world_mut();
        let count = world
            .query_filtered::<Entity, (With<scene::PineCrown>, Without<NotShadowCaster>)>()
            .iter(world)
            .count();
        println!("{light:?}: {count} casting");
        if light == Day {
            assert_eq!(count, near);
        } else {
            assert!(count > near && count < near + far);
        }
    }
}

// Keep the GPU scene between edits, but submit no frames while idle.
fn watch_views() {
    use std::fs;
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Shot {
        full: bool,
        views: Vec<[f32; 5]>,
    }
    let dir = std::path::Path::new("target/preview/live");
    fs::create_dir_all(dir).unwrap();
    let camera = dir.join("views.json");
    let layout = dir.join("layout.json");
    if !layout.exists() {
        fs::copy("assets/world/layout.json", &layout).unwrap();
    }
    // An empty list is a stop request from the previous session.
    if !camera.exists()
        || fs::read_to_string(&camera)
            .ok()
            .and_then(|json| serde_json::from_str::<Shot>(json.trim_start_matches('\u{feff}')).ok())
            .is_some_and(|shot| shot.views.is_empty())
    {
        fs::write(&camera, r#"{"full":false,"views":[[0,-3.1,0,1.1,-13]]}"#).unwrap();
    }
    println!("Watching {dir:?} for edits. An empty views list stops the session.");
    let (mut app, handle) = loaded_profile(None, PILOT);
    let mut size = PILOT;
    let mut previous = None;
    let mut applied = None;
    let mut last_edit = Instant::now();
    while last_edit.elapsed() < Duration::from_secs(120) {
        std::thread::sleep(Duration::from_millis(80));
        // Editors may briefly replace or truncate a file during save.
        let (Ok(json), Ok(scene)) = (fs::read_to_string(&camera), fs::read_to_string(&layout))
        else {
            continue;
        };
        let request = (json, scene);
        if previous.as_ref() == Some(&request) {
            continue;
        }
        let (json, scene) = previous.insert(request);
        last_edit = Instant::now();
        let Shot { full, views } = match serde_json::from_str(json.trim_start_matches('\u{feff}')) {
            Ok(shot) => shot,
            Err(error) => {
                eprintln!("views.json: {error}");
                continue;
            }
        };
        if views.is_empty() {
            return;
        }
        if applied.as_ref() != Some(scene) {
            let live = match world::Live::draft(scene) {
                Ok(live) => live,
                Err(error) => {
                    eprintln!("layout.json: {error}");
                    continue;
                }
            };
            app.insert_resource(live);
            while app.world().resource::<world::Live>().draft_pending() {
                assert!(
                    last_edit.elapsed() < Duration::from_secs(10),
                    "layout timeout"
                );
                app.update();
            }
            app.world_mut().remove_resource::<world::Live>();
            applied = Some(scene.clone());
        }
        let target = if full { SIZE } else { PILOT };
        if target != size {
            size = target;
            app.world_mut()
                .resource_mut::<Assets<Image>>()
                .get_mut(&handle)
                .unwrap()
                .resize(bevy::render::render_resource::Extent3d {
                    width: size.x,
                    height: size.y,
                    depth_or_array_layers: 1,
                });
        }
        capture_views(&mut app, &handle, size, views);
        println!("Preview ready at {size} in {:?}", last_edit.elapsed());
    }
}

fn capture_views(app: &mut App, handle: &Handle<Image>, size: UVec2, views: Vec<[f32; 5]>) {
    for (i, [x, z, tx, ty, tz]) in views.into_iter().enumerate() {
        {
            let mut walk = app.world_mut().resource_mut::<Walk>();
            walk.position = Vec2::new(x, z);
            let delta = Vec3::new(tx, ty, tz) - walk.camera().translation;
            walk.yaw = (-delta.x).atan2(-delta.z);
            walk.pitch = delta.y.atan2(delta.xz().length());
            walk.hud = false;
        }
        for _ in 0..12 {
            app.update();
        }
        let frame = snapshot(app, handle);
        assert_eq!(frame.size(), size);
        frame
            .try_into_dynamic()
            .unwrap()
            .into_rgb8()
            .save(format!("target/preview/view-{i}.part.png"))
            .unwrap();
        std::fs::rename(
            format!("target/preview/view-{i}.part.png"),
            format!("target/preview/view-{i}.png"),
        )
        .unwrap();
    }
}

#[test]
#[ignore = "cloud drift in the sky and its reflection"]
fn cloud_layers() {
    let (mut app, handle) = after_opening();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ));
    std::fs::create_dir_all("target/lake").unwrap();
    *app.world_mut().resource_mut::<Walk>() = Walk {
        position: Vec2::new(-2.5, -21.7),
        yaw: 0.17,
        pitch: 0.14,
        hud: false,
        ..default()
    };
    let mut frames = Vec::new();
    let pi = std::f32::consts::PI;
    for (i, phase) in [0., 0.035, 0.37, pi - 0.00001, pi + 0.00001]
        .into_iter()
        .enumerate()
    {
        let w = app.world_mut();
        let angle = Quat::from_rotation_y(phase);
        w.query_filtered::<&mut bevy::light::Skybox, With<IsDefaultUiCamera>>()
            .single_mut(w)
            .unwrap()
            .rotation = angle;
        for _ in 0..18 {
            app.update();
        }
        let w = app.world_mut();
        let mirror = w
            .query_filtered::<&bevy::light::Skybox, Without<IsDefaultUiCamera>>()
            .single(w)
            .unwrap();
        assert!(mirror.rotation.abs_diff_eq(angle, 1e-6));
        let frame = snapshot(&mut app, &handle)
            .try_into_dynamic()
            .unwrap()
            .into_rgb8();
        frame.save(format!("target/lake/sky{i}.png")).unwrap();
        // Keep only the upper band to avoid confusing movement on the water
        // with actual cloud drift.
        let mut pixels = frame.into_raw();
        pixels.truncate(pixels.len() / 4);
        frames.push(pixels);
    }
    let change = |a: usize, b: usize| {
        let n = frames[a].len();
        let delta: u64 = frames[a][..n]
            .iter()
            .zip(&frames[b][..n])
            .map(|(x, y)| u64::from(x.abs_diff(*y)))
            .sum();
        delta as f64 / n as f64
    };
    println!(
        "Cloud drift {:.3}, phase wrap {:.3}",
        change(0, 1),
        change(3, 4)
    );
    assert!(change(0, 1) > 0.5);
    assert!(change(3, 4) < 1.);
}

// Resizing can replace the GPU texture while the water still samples the old
// view. Compare the same pose before and after a lighting change forces a rebind.
#[test]
#[ignore = "GPU reflection from the hillside and pier after resizing"]
fn lake_tilt() {
    let (mut app, handle) = after_opening();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ));
    let dir = "target/lake-tilt";
    std::fs::create_dir_all(dir).unwrap();
    // Resize first in the garden, then again with the reflection camera active.
    for size in [PILOT, SIZE] {
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .get_mut(&handle)
            .unwrap()
            .resize(bevy::render::render_resource::Extent3d {
                width: size.x,
                height: size.y,
                ..default()
            });
        for _ in 0..8 {
            app.update();
        }
        let series = |app: &mut App, stage: &str| {
            let mut samples = Vec::new();
            for (name, x, z, yaw, pitch, top, bottom) in [
                ("level", 0.1, -14.1, 0., -0.12, 45, 57),
                ("tilt", 0.1, -14.1, 0., -0.32, 30, 44),
                ("pier", -2.5, -21.7, 0.17, -0.24, 48, 70),
            ] {
                *app.world_mut().resource_mut::<Walk>() = Walk {
                    position: Vec2::new(x, z),
                    yaw,
                    pitch,
                    hud: false,
                    ..default()
                };
                for _ in 0..18 {
                    app.update();
                }
                let image = snapshot(app, &handle)
                    .try_into_dynamic()
                    .unwrap()
                    .into_rgb8();
                assert_eq!(image.dimensions(), (size.x, size.y));
                image
                    .save(format!("{dir}/{}-{stage}-{name}.png", size.x))
                    .unwrap();
                // Compare a patch on the lake, away from moving tree silhouettes.
                let mut patch = Vec::new();
                for y in size.y * top / 100..size.y * bottom / 100 {
                    for x in size.x * 37 / 100..size.x * 46 / 100 {
                        patch.extend_from_slice(&image.get_pixel(x, y).0);
                    }
                }
                samples.push((name, patch));
            }
            samples
        };
        let shots = series(&mut app, "resize");
        app.world_mut().resource_mut::<Walk>().light = walk::Light::Dawn;
        for _ in 0..15 {
            app.update();
        }
        let reference = series(&mut app, "reset");
        for ((name, a), (_, b)) in shots.iter().zip(&reference) {
            let delta: u64 = a
                .iter()
                .zip(b)
                .map(|(&a, &b)| u64::from(a.abs_diff(b)))
                .sum();
            let error = delta as f64 / a.len() as f64;
            println!("{} {name}: mean RGB difference {error:.2}/255", size.x);
            assert!(error < 10., "stale reflection in {name} at {size}");
        }
    }
}

impl timings::Sample {
    fn csv(&self) -> String {
        let ms = |d: Duration| format!("{:.4}", d.as_secs_f64() * 1000.);
        format!(
            "{},{},{},{}",
            ms(self.frame),
            ms(self.main),
            ms(self.render),
            self.gpu.map(ms).unwrap_or_default()
        )
    }
}

#[test]
#[ignore = "lake comparison at native resolution"]
fn measure_lake() {
    use crate::walk::Light::*;
    use std::fmt::Write;

    let (mut app, handle) = after_opening();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_secs_f64(1. / 60.),
    ));
    let dir = "target/lake";
    std::fs::create_dir_all(dir).unwrap();
    let mut csv = String::from("view,frame,milliseconds,main_ms,render_ms,gpu_ms\n");
    let mut all = Vec::new();
    for (name, x, z, yaw, pitch, light) in [
        ("lounge", 0., 2.85, 0., -0.07, Day),
        ("deck", 0., -5.34, 0., -0.21, Day),
        ("bridge", 3.16, -3.76, -1.58, -0.10, Day),
        ("stairs", -6.19, -3.92, 1.48, -0.38, Day),
        ("kitchen", -14.48, -6.98, 2.32, -0.13, Day),
        ("sauna", 8.53, -1.82, -1.42, -0.12, Day),
        ("foreshore", -10.75, -9.75, 0.18, -0.23, Day),
        ("gazebo", -11.42, -14.26, 2.43, 0.05, Day),
        ("along", 3.45, -13.1, 1.27, -0.18, Day),
        ("bank", -2.50, -17.52, std::f32::consts::PI, 0.21, Day),
        ("bank-dawn", -2.50, -17.52, std::f32::consts::PI, 0.21, Dawn),
        (
            "bank-sunset",
            -2.50,
            -17.52,
            std::f32::consts::PI,
            0.21,
            Sunset,
        ),
        ("bank-dusk", -2.50, -17.52, std::f32::consts::PI, 0.21, Dusk),
        ("joint", -2.50, -15.52, 0., -0.56, Day),
        ("side", -5.06, -17.58, -0.92, -0.30, Day),
        ("beach", -2.5, -23.92, std::f32::consts::PI, 0.17, Day),
        ("home-dawn", -2.5, -23.92, std::f32::consts::PI, 0.17, Dawn),
        (
            "home-sunset",
            -2.5,
            -23.92,
            std::f32::consts::PI,
            0.17,
            Sunset,
        ),
        ("home-dusk", -2.5, -23.92, std::f32::consts::PI, 0.17, Dusk),
        ("dawn", -2.5, -21.7, 0.17, -0.15, Dawn),
        ("day", -2.5, -21.7, 0.17, -0.15, Day),
        ("sunset", -2.5, -21.7, 0.17, -0.15, Sunset),
        ("night", -2.5, -21.7, 0.17, -0.15, Dusk),
    ] {
        *app.world_mut().resource_mut::<Walk>() = Walk {
            position: Vec2::new(x, z),
            yaw,
            pitch,
            light,
            hud: false,
            ..default()
        };
        app.update();
        // Warm the whole arc so a material first seen on a turn is also ready.
        let sweep = |i, n| yaw + 0.24 * (std::f32::consts::TAU * i as f32 / n as f32).sin();
        for i in 0..48 {
            app.world_mut().resource_mut::<Walk>().yaw = sweep(i, 48);
            app.update();
        }
        let samples = timings::measure(&mut app, 120, |app, i| {
            app.world_mut().resource_mut::<Walk>().yaw = sweep(i, 120);
        });
        let mut frames = Vec::new();
        for (i, sample) in samples.iter().enumerate() {
            writeln!(csv, "{name},{i},{}", sample.csv()).unwrap();
            frames.push(sample.frame);
        }
        all.extend(&frames);
        println!("Lake {name}");
        report_intervals(&mut frames);
        app.world_mut().resource_mut::<Walk>().yaw = yaw;
        for _ in 0..10 {
            app.update();
        }
        snapshot(&mut app, &handle)
            .try_into_dynamic()
            .unwrap()
            .into_rgb8()
            .save(format!("{dir}/{name}.png"))
            .unwrap();
    }
    println!("Lake TOTAL");
    report_intervals(&mut all);
    std::fs::write(format!("{dir}/frames.csv"), csv).unwrap();
}

fn render_target(
    with_event_loop: bool,
    synchronous_pipeline_compilation: bool,
    size: UVec2,
) -> (App, Handle<Image>) {
    render_with(
        with_event_loop,
        synchronous_pipeline_compilation,
        size,
        |app| setup(app, crate::interactions::RULES),
    )
}

pub(crate) fn render_with(
    with_event_loop: bool,
    synchronous_pipeline_compilation: bool,
    size: UVec2,
    setup: impl FnOnce(&mut App),
) -> (App, Handle<Image>) {
    let mut app = App::new();
    let plugins = DefaultPlugins
        .build()
        .disable::<bevy::log::LogPlugin>()
        .disable::<bevy::audio::AudioPlugin>()
        .set(bevy::render::RenderPlugin {
            synchronous_pipeline_compilation,
            ..default()
        })
        .set(WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        });
    app.add_plugins(if with_event_loop {
        plugins.set(WinitPlugin {
            run_on_any_thread: true,
        })
    } else {
        plugins.disable::<WinitPlugin>()
    });
    setup(&mut app);
    timings::install(&mut app);
    // Without a swapchain the CPU can enqueue hundreds of frames, then stall
    // on a driver limit. Keep at most two GPU frames in flight for timing.
    use bevy::render::{
        Render, RenderApp, RenderSystems,
        render_resource::PollType,
        renderer::{RenderDevice, RenderQueue},
    };
    let mut previous = None;
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        (move |device: Res<RenderDevice>, queue: Res<RenderQueue>, probe: Res<timings::Probe>| {
            if let Some(submission) = previous.replace(queue.submit([])) {
                probe.poll_started();
                device
                    .poll(PollType::Wait {
                        submission_index: Some(submission),
                        timeout: Some(Duration::from_secs(30)),
                    })
                    .expect("previous GPU frame did not finish");
                probe.poll_finished();
            }
        })
        .in_set(RenderSystems::Cleanup),
    );
    let mut target = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    target.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let handle = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    let view = RenderTarget::from(handle.clone());
    app.add_systems(
        PostStartup,
        move |mut commands: Commands, camera: Single<Entity, With<IsDefaultUiCamera>>| {
            commands
                .entity(*camera)
                .insert((view.clone(), bevy::camera::ShadowLodOrigin));
        },
    );
    (app, handle)
}

// Measure consecutive loop iterations, including outliers. These are intervals
// on the host, not GPU timestamps or presentation times on a monitor.
fn report_intervals(samples: &mut [Duration]) {
    let ms = |d: Duration| d.as_secs_f64() * 1000.;
    let first = ms(samples[0]);
    let slowest = samples
        .iter()
        .enumerate()
        .max_by_key(|(_, t)| *t)
        .unwrap()
        .0
        + 1;
    println!("Longest interval at frame {slowest}");
    samples.sort_unstable();
    let percentile = |p: usize| ms(samples[(samples.len() * p).div_ceil(100) - 1]);
    let over = |limit| samples.iter().filter(|d| ms(**d) > limit).count();
    println!(
        "Intervals {}: first {first:.3}, p50 {:.3}, p95 {:.3}, p99 {:.3}, max {:.3} ms; over 16.67 ms: {}, over 25 ms: {}, over 33.33 ms: {}",
        samples.len(),
        percentile(50),
        percentile(95),
        percentile(99),
        percentile(100),
        over(1000. / 60.),
        over(25.),
        over(1000. / 30.)
    );
}

// No native window, so the event loop always selects the unfocused slot.
#[test]
#[ignore = "measure the Windows event loop and real GPU without opening a window"]
fn measure_pacing() {
    use bevy::winit::{EventLoopProxyWrapper, WinitSettings, WinitUserEvent};
    use pacing::Mode::*;
    use walk::Light::*;
    let (mut app, _image) = render_target(true, true, SIZE);
    pacing::install(&mut app);
    let phases = [
        (Active, Day),
        (Still, Day),
        (Background, Day),
        (Asleep, Day),
        (Active, Day),
        (Active, Dusk),
        (Active, Sunset),
    ];
    let mut phase = 0;
    let mut warmup = 48;
    let mut intervals = Vec::with_capacity(800);
    let mut previous = Instant::now();
    let mut start = None;
    let mut failed = false;
    app.add_systems(
        Update,
        move |mut config: ResMut<WinitSettings>,
              mut walk: ResMut<Walk>,
              resume: Res<pacing::Resume>,
              bulb: Option<Res<scene::Bulb>>,
              forest: Option<Res<scene::ForestReady>>,
              proxy: Res<EventLoopProxyWrapper>,
              mut exit: MessageWriter<AppExit>| {
            if bulb.is_none() || forest.is_none() || phase == phases.len() {
                return;
            }
            if warmup > 0 {
                warmup -= 1;
                return;
            }
            let (mode, _) = phases[phase];
            if let Some(t) = start {
                let now = Instant::now();
                let elapsed = now.duration_since(t).as_secs_f64();
                intervals.push(now.duration_since(previous));
                previous = now;
                if mode == Active && !resume.holding() {
                    walk.look(Vec2::new(0.025, 0.));
                }
                let duration = if mode == Active { 11.99 } else { 3.95 };
                if elapsed < duration {
                    return;
                }
                let frames = intervals.len();
                let automatic = frames - usize::from(mode == Asleep);
                let hz = automatic as f64 / elapsed;
                println!("{mode:?}: {automatic} scheduled updates in {elapsed:.3}s, {hz:.2} Hz");
                // A cold GPU can take longer to resume than to switch lights.
                // Always report the complete run, including the first 10 frames.
                let mut steady_hz = hz;
                if phase > 0 && phases[phase - 1].0 == Asleep {
                    let startup: Duration = intervals.iter().take(10).sum();
                    failed |= startup > Duration::from_millis(500) || frames <= 10;
                    steady_hz =
                        frames.saturating_sub(10) as f64 / (elapsed - startup.as_secs_f64());
                    println!("Resume: first 10 in {startup:?}, then {steady_hz:.2} Hz");
                }
                if mode == Active {
                    report_intervals(&mut intervals);
                }
                failed |= match mode {
                    Active => !(59.0..=61.0).contains(&steady_hz),
                    Still => !(14.0..=21.5).contains(&hz),
                    Background => !(0.7..=1.3).contains(&hz),
                    Asleep => frames != 1, // The single explicit wake ends this phase.
                };
                phase += 1;
                if phase == phases.len() {
                    exit.write(if failed {
                        AppExit::error()
                    } else {
                        AppExit::Success
                    });
                    return;
                }
            }
            let (mode, light) = phases[phase];
            walk.light = light;
            walk.lit = light != Day;
            let settings = pacing::settings(mode);
            config.unfocused_mode = settings.update_mode(matches!(mode, Active | Still));
            if mode == Asleep {
                let wake = (**proxy).clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(4));
                    let _ = wake.send_event(WinitUserEvent::WakeUp);
                });
            }
            println!(
                "Begin {mode:?} at {} ms ({:?})",
                std::time::UNIX_EPOCH.elapsed().unwrap().as_millis(),
                walk.light
            );
            intervals.clear();
            previous = Instant::now();
            start = Some(previous);
        },
    );
    assert_eq!(app.run(), AppExit::Success);
}

// Repeated warm-to-cold comparisons keep the first frame and GPU wait in the sample.
#[test]
#[ignore = "cold frame latency"]
fn measure_wakes() {
    use bevy::render::{render_resource::PollType, renderer::RenderDevice};
    let (mut app, _image) = loaded_offscreen();
    pacing::install(&mut app);
    for _ in 0..65 {
        app.update();
    }
    let device = app.world().resource::<RenderDevice>().clone();
    let wait = || {
        device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: Some(Duration::from_secs(8)),
            })
            .unwrap();
    };
    for delay in [0, 4500, 4500, 8500] {
        for _ in 0..60 {
            app.update();
        }
        wait();
        std::thread::sleep(Duration::from_millis(delay));
        let start = Instant::now();
        let mut spans = Vec::new();
        let mut release = None;
        let mut motion = Vec::new();
        let mut last_motion: Option<Instant> = None;
        for _ in 0..64 {
            let frame = Instant::now();
            app.update();
            if !app.world().resource::<pacing::Resume>().holding() {
                if let Some(last) = last_motion.replace(Instant::now()) {
                    motion.push(last.elapsed().as_secs_f32() * 1000.);
                } else {
                    release = Some(start.elapsed());
                }
                app.world_mut()
                    .resource_mut::<Walk>()
                    .look(Vec2::new(0.018, 0.));
            } else {
                assert!(app.world().resource::<Time>().delta().is_zero());
            }
            let span = frame.elapsed().as_secs_f32() * 1000.;
            spans.push(span.round() as u32);
            if let Some(left) = Duration::from_secs_f64(1. / 60.).checked_sub(frame.elapsed()) {
                std::thread::sleep(left)
            }
        }
        wait();
        assert!(release.is_some() && !motion.is_empty());
        motion.sort_unstable_by(f32::total_cmp);
        println!(
            "Slept {delay} ms, released {:.1} ms, {} moving intervals, median {:.2} ms p95 {:.2} ms max {:.2} ms, first 10 update costs {:?} ms",
            release.unwrap().as_secs_f32() * 1000.,
            motion.len(),
            motion[motion.len() / 2],
            motion[motion.len() * 95 / 100],
            motion.last().unwrap(),
            &spans[..10]
        );
    }
}

#[test]
#[ignore = "measure portal culling"]
fn measure_portal() {
    use bevy::camera::visibility::VisibleEntities;
    let (mut app, handle) = loaded_offscreen();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ));
    app.world_mut().resource_mut::<Walk>().hud = false;
    let mut total = [0.; 2];
    let mut views = Vec::new();
    // Let clocks, shadow maps and temporal history settle before either arm.
    for _ in 0..120 {
        app.update();
    }
    for pass in 0..4 {
        for clip in [pass % 2 == 1, pass % 2 == 0] {
            if clip {
                app.world_mut().remove_resource::<portal::Bypass>();
            } else {
                app.insert_resource(portal::Bypass);
            }
            for _ in 0..50 {
                app.update();
            }
            let w = app.world_mut();
            let count = w
                .query_filtered::<&VisibleEntities, With<IsDefaultUiCamera>>()
                .single(w)
                .unwrap()
                .len(std::any::TypeId::of::<Mesh3d>());
            let start = Instant::now();
            for _ in 0..150 {
                app.update();
            }
            let seconds = start.elapsed().as_secs_f64();
            total[usize::from(clip)] += seconds;
            println!("Portal {clip} count {count} FPS {:.2}", 150. / seconds);
            if pass == 0 || (pass == 1 && clip) {
                views.push((
                    count,
                    snapshot(&mut app, &handle)
                        .try_into_dynamic()
                        .unwrap()
                        .into_rgb8(),
                ));
            }
        }
    }
    let before = views[0].0;
    let after = views[1].0;
    let mut err = 0u64;
    let mut bad = 0;
    for (a, b) in views[0].1.as_raw().iter().zip(views[1].1.as_raw()) {
        err += u64::from(a.abs_diff(*b));
        bad += usize::from(a.abs_diff(*b) > 16);
    }
    let mean = err as f64 / views[0].1.as_raw().len() as f64;
    // Consecutive captures with clipping enabled quantify normal TAA noise.
    let unchanged = views[1]
        .1
        .as_raw()
        .iter()
        .zip(views[2].1.as_raw())
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum::<u64>() as f64
        / views[1].1.as_raw().len() as f64;
    println!(
        "Portal {before} -> {after}, fps {:.2} -> {:.2}, MAE {mean:.3}, control {unchanged:.3}, changed channels {bad}",
        600. / total[0],
        600. / total[1]
    );
    assert!(after < before && mean < 1.);
}

#[test]
#[ignore = "exercise startup, asynchronous scene loading and camera handoff"]
fn measure_opening() {
    // Match the executable's default asynchronous pipeline compilation.
    let (mut app, _target) = render_target(false, false, SIZE);
    app.insert_resource(walk::begin());
    app.world_mut().spawn(Window {
        visible: false,
        ..window()
    });
    app.add_systems(Update, walk::opening.before(present));
    pacing::install(&mut app);
    let start = Instant::now();
    while app.plugins_state() == PluginsState::Adding {
        assert!(start.elapsed() < Duration::from_secs(90));
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    let mut interior = None;
    let mut forest = None;
    let mut first = None;
    let mut prev = Instant::now();
    let mut frames = Vec::new();
    let mut primed = false;
    let mut last_pending = None;
    loop {
        let last = app.world().resource::<Walk>().clone();
        app.update();
        let w = app.world_mut();
        let warming = w
            .query_filtered::<Has<bevy::camera::visibility::NoCpuCulling>, With<IsDefaultUiCamera>>(
            )
            .single(w)
            .unwrap();
        primed |= warming && w.contains_resource::<scene::ForestReady>();
        let elapsed = start.elapsed();
        if app.world().resource::<pacing::ShaderWarmup>().pending() {
            last_pending = Some(elapsed);
        }
        assert!(elapsed < Duration::from_secs(90));
        if app.world().contains_resource::<scene::Bulb>() {
            interior.get_or_insert(elapsed);
        }
        if app.world().contains_resource::<scene::ForestReady>() {
            forest.get_or_insert(elapsed);
        }
        let walk = app.world().resource::<Walk>();
        if forest.is_none() || interior.is_none() {
            assert!(walk.pitch > 1.3);
        }
        if walk.pitch < 1.3 {
            first.get_or_insert(elapsed);
            assert!(last.camera().rotation.angle_between(walk.camera().rotation) < 0.12);
            frames.push(prev.elapsed());
        }
        prev = Instant::now();
        if walk.opening.is_none() {
            assert!(primed && !warming);
            assert!((walk.eye - 1.55).abs() < 0.001);
            break;
        }
    }
    println!(
        "Opening studio {:?}, forest {:?}, tilt {:?}, standing {:?}",
        interior.unwrap(),
        forest.unwrap(),
        first.unwrap(),
        start.elapsed()
    );
    println!("Last pending shader at {last_pending:?}");
    report_intervals(&mut frames);
}

// Match the recorded path. Keep relative motion in the image, freeze the wind,
// and sample the same area just to the left of the central mullions.
#[test]
#[ignore = "track outdoor shade and measure glazing"]
fn check_passage() {
    let (mut app, handle) = loaded_offscreen();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ));
    let out = "target/passage";
    std::fs::create_dir_all(out).unwrap();
    let mut luma = Vec::new();
    let mut fixed = None;
    for step in 0..=24 {
        let z = -1.78 - step as f32 * 0.16;
        *app.world_mut().resource_mut::<Walk>() = Walk {
            position: Vec2::new(0., z),
            yaw: 0.,
            pitch: 0.,
            hud: false,
            wind: false,
            ..default()
        };
        for _ in 0..if step == 0 { 52 } else { 6 } {
            app.update();
        }
        let frame = snapshot(&mut app, &handle).try_into_dynamic().unwrap();
        let w = app.world_mut();
        let layers = w.query::<&bevy::light::Cascades>().single(w).unwrap();
        let cascades = layers.cascades.values().next().unwrap();
        let projection = cascades.last().unwrap().clip_from_world;
        assert_eq!(*fixed.get_or_insert(projection), projection);
        let tile = frame.crop_imm(880, 284, 832, 540).into_rgb8();
        let green = tile.pixels().map(|p| u64::from(p[1])).sum::<u64>() as f64
            / f64::from(tile.width() * tile.height());
        luma.push(green);
        tile.save(format!("{out}/step-{step:02}.png")).unwrap();
    }
    println!("Passage green {luma:.1?}");
    let w = app.world_mut();
    let glass: Vec<_> = w
        .query::<(Entity, &bevy::gltf::GltfMaterialName)>()
        .iter(w)
        .filter_map(|(id, name)| (name.0 == "Glass panes").then_some(id))
        .collect();
    assert!(!glass.is_empty());
    *w.resource_mut::<Walk>() = Walk {
        light: walk::Light::Dusk,
        lit: true,
        position: Vec2::new(0., 0.38),
        pitch: 0.02,
        hud: false,
        wind: false,
        ..default()
    };
    let mut levels = Vec::new();
    for show in [true, false] {
        if !show {
            for id in &glass {
                app.world_mut().entity_mut(*id).insert(Visibility::Hidden);
            }
        }
        for _ in 0..42 {
            app.update();
        }
        let frame = snapshot(&mut app, &handle)
            .try_into_dynamic()
            .unwrap()
            .into_rgb8();
        frame.save(format!("{out}/dusk-{show}.png")).unwrap();
        let mut sums = [0u64; 2];
        for (sum, left) in sums.iter_mut().zip([313, 2640]) {
            for y in 360..687 {
                for x in left..left + 487 {
                    let [r, g, b] = frame.get_pixel(x, y).0;
                    *sum += u64::from(r) + 2 * u64::from(g) + u64::from(b);
                }
            }
        }
        levels.push(sums.map(|v| v as f64 / (4. * 327. * 487.)));
    }
    println!(
        "Dusk panes with glass {:.2?}, without {:.2?}",
        levels[0], levels[1]
    );
    for i in 0..2 {
        assert!(
            (levels[0][i] - levels[1][i]).abs() < 2.,
            "pane changed dusk luminance"
        );
    }
}

pub(crate) fn loaded_offscreen() -> (App, Handle<Image>) {
    loaded_profile(None, SIZE)
}

fn loaded_profile(profile: Option<world::Live>, size: UVec2) -> (App, Handle<Image>) {
    let (mut app, handle) = render_target(false, true, size);
    if let Some(live) = profile {
        app.insert_resource(live);
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    while app.plugins_state() == PluginsState::Adding {
        assert!(Instant::now() < deadline, "plugins did not initialize");
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    while !app.world().contains_resource::<scene::Bulb>()
        || !app.world().contains_resource::<scene::ForestReady>()
    {
        assert!(
            Instant::now() < deadline,
            "GLB timeout, studio ready {}, forest ready {}",
            app.world().contains_resource::<scene::Bulb>(),
            app.world().contains_resource::<scene::ForestReady>()
        );
        app.update();
    }
    std::fs::create_dir_all("target/preview").unwrap();
    (app, handle)
}

#[derive(Resource, Default)]
struct Key(Option<KeyCode>);

pub(crate) fn tap(app: &mut App, key: KeyCode) {
    if !app.world().contains_resource::<Key>() {
        app.init_resource::<Key>().add_systems(
            PreUpdate,
            (|mut keys: ResMut<ButtonInput<KeyCode>>, mut tap: ResMut<Key>| {
                if let Some(key) = tap.0.take() {
                    keys.press(key);
                }
            })
            .after(bevy::input::InputSystems),
        );
    }
    app.world_mut().resource_mut::<Key>().0 = Some(key);
    app.update();
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
    app.update();
}

pub(crate) fn snapshot(app: &mut App, handle: &Handle<Image>) -> Image {
    let deadline = Instant::now() + Duration::from_secs(30);
    let (send, receive) = std::sync::mpsc::channel();
    app.world_mut()
        .spawn(Screenshot::image(handle.clone()))
        .observe(move |event: On<ScreenshotCaptured>| {
            send.send(event.image.clone()).unwrap();
        });
    loop {
        if let Ok(frame) = receive.try_recv() {
            return frame;
        }
        assert!(Instant::now() < deadline, "no frame");
        app.update();
    }
}

// The wallpaper camera is just beyond the railing. Interactive bounds stay put.
fn wallpaper() -> Walk {
    Walk {
        position: Vec2::new(0., -6.4),
        pitch: -0.095,
        hud: false,
        ..default()
    }
}

// Turn along the facade at either end of the terrace.
fn side_view(side: f32, down: bool) -> Walk {
    Walk {
        position: Vec2::new(side * 3.11, -3.08),
        yaw: -side * 1.63,
        pitch: if down { -0.74 } else { -0.08 },
        hud: false,
        ..default()
    }
}

// Run explicitly on a GPU. The test drives the same Walk as keyboard and mouse.
#[test]
#[ignore = "renders the walkthrough to target/preview on a graphics adapter"]
fn render_walkthrough() {
    let (mut app, handle) = loaded_offscreen();
    let mut light_on = 0;
    let mut daylight = 0;
    let mut sunset_warmth = 0;
    for name in [
        "studio",
        "light",
        "dark",
        "deck",
        "return",
        "lounge",
        "gold",
        "evening",
        "loft",
        "sunset",
        "workspace",
        "amber",
        "twilight",
        "dawn",
        "left",
        "right",
        "west",
        "east",
        "west-down",
        "east-down",
        "rear-west",
        "rear-east",
        "gap",
        "garden",
        "pavilion",
        "bend",
        "shelter",
        "wild-roses",
        "cornflowers",
        "side-lane",
        "bed",
        "ceiling",
        "sit",
        "stand",
        "awake",
        "canopy",
        "sunset-path",
        "monitor",
        "day-photo",
        "bedding",
        "codex",
        "from-chair",
        "read-screen",
        "phone",
        "treeline",
        "west-crown",
        "evening-pines",
        "dusk-window",
        "late-codex",
    ] {
        {
            let mut walk = app.world_mut().resource_mut::<Walk>();
            match name {
                "light" => {
                    walk.look(Vec2::new(0.0, 0.15));
                    walk.walk(Vec2::NEG_X, 1.68 / 3.);
                    walk.walk(Vec2::NEG_Y, 1.94 / 3.);
                    assert!(walk.can_reach_lamp(&crate::interactions::RULES.lamp));
                    assert!(!walk.lit);
                    walk.interact(&crate::interactions::RULES.lamp);
                    assert!(walk.lit);
                }
                "dark" => {
                    walk.interact(&crate::interactions::RULES.lamp);
                    assert!(!walk.lit);
                }
                "deck" => {
                    walk.walk(Vec2::X, 1.68 / 3.);
                    walk.walk(Vec2::NEG_Y, 1.57);
                    assert!(walk.on_deck());
                }
                "return" => {
                    walk.hud = false;
                    walk.look(Vec2::new(std::f32::consts::PI, -0.035));
                }
                "gold" | "sunset" => walk.next_light(),
                "evening" => {
                    walk.next_light();
                    assert_eq!(walk.light, walk::Light::Dusk);
                }
                "amber" => {
                    *walk = Walk::default();
                    walk.hud = false;
                    walk.next_light();
                }
                "twilight" => {
                    walk.next_light();
                    walk.walk(Vec2::NEG_Y, 2.45);
                    walk.look(Vec2::new(0.54, 0.12));
                    assert!(walk.on_deck());
                    assert_eq!(walk.light, walk::Light::Dusk);
                }
                "dawn" => {
                    walk.next_light();
                    assert_eq!(walk.light, walk::Light::Dawn);
                    assert!(!walk.lit);
                }
                "left" | "right" => {
                    if name == "left" {
                        walk.next_light();
                        assert_eq!(walk.light, walk::Light::Day);
                        assert!(!walk.lit);
                        walk.yaw = 0.;
                        walk.pitch = -0.07;
                        walk.walk(Vec2::NEG_Y, 0.39);
                        walk.walk(Vec2::NEG_X, 0.46);
                    } else {
                        walk.walk(Vec2::X, 0.92);
                    }
                    assert!(walk.on_deck());
                    assert!((walk.position.x.abs() - 1.38).abs() < 0.001);
                }
                "workspace" | "from-chair" | "read-screen" => {
                    let sitting = name == "from-chair";
                    *walk = Walk {
                        position: if sitting {
                            Vec2::new(3.395, 0.90)
                        } else {
                            Vec2::new(2.99, 0.68)
                        },
                        yaw: walk::LAPTOP_YAW,
                        pitch: if sitting { -0.346 } else { -0.55 },
                        eye: if sitting { 1.152 } else { 1.55 },
                        hud: false,
                        ..default()
                    };
                    if name == "read-screen" {
                        walk.interact(&crate::interactions::RULES.lamp);
                        assert!(walk.inspecting);
                        for _ in 0..30 {
                            walk.focus_step(1. / 60.);
                        }
                    }
                }
                "lounge" | "loft" => {
                    *walk = Walk::default();
                    walk.hud = false;
                    let (x, forward, yaw, pitch): (f32, f32, f32, f32) = match name {
                        "lounge" => (-1.59, 0.03, 0.45, 0.02),
                        "loft" => (2.65, 0.07, -0.65, 0.015),
                        _ => unreachable!(),
                    };
                    walk.walk(Vec2::X * x.signum(), x.abs() / 3.);
                    walk.walk(Vec2::NEG_Y, forward / 3.);
                    walk.look(Vec2::new(yaw, pitch));
                }
                "west" | "west-down" | "east" | "east-down" => {
                    // Look past the bridges at the slopes on either side of the beach.
                    let side = if name.starts_with("west") { -1. } else { 1. };
                    *walk = Walk {
                        position: Vec2::new(3.11 * side, -5.12),
                        yaw: -1.05 * side,
                        pitch: if name.ends_with("down") { -0.74 } else { -0.14 },
                        hud: false,
                        ..default()
                    };
                }
                "rear-west" | "rear-east" => {
                    *walk = Walk {
                        position: if name == "rear-west" {
                            Vec2::new(-6.31, -3.70)
                        } else {
                            Vec2::new(5.52, -4.24)
                        },
                        yaw: std::f32::consts::PI,
                        pitch: -0.035,
                        hud: false,
                        ..default()
                    };
                }
                "gap" => {
                    *walk = Walk {
                        position: Vec2::new(-2.1, -5.44),
                        yaw: 0.66,
                        pitch: -0.135,
                        hud: false,
                        ..default()
                    };
                }
                "garden" | "pavilion" | "bend" | "shelter" => {
                    let (x, z, yaw, pitch) = match name {
                        "garden" => (0., -5.7, -0.07, -0.35),
                        "pavilion" => (-10.75, -13.27, 2.12, -0.16),
                        "bend" => (-10.75, -4.1, 0., -0.44),
                        _ => (-14.19, -12.32, std::f32::consts::PI, -0.4),
                    };
                    *walk = Walk {
                        position: Vec2::new(x, z),
                        yaw,
                        pitch,
                        hud: false,
                        ..default()
                    };
                }
                // Inspect the wildflowers under the terrace and the first stair flight.
                "wild-roses" | "cornflowers" | "side-lane" => {
                    let (x, z, eye, yaw, pitch) = match name {
                        "wild-roses" => (-2.73, -6.11, 0.28, 0.77, -0.46),
                        "cornflowers" => (2.22, -6.13, 0.24, -0.5, -0.48),
                        _ => (-5.77, -3.95, 1.55, std::f32::consts::FRAC_PI_2, -0.47),
                    };
                    *walk = Walk {
                        position: Vec2::new(x, z),
                        eye,
                        yaw,
                        pitch,
                        hud: false,
                        ..default()
                    };
                }
                "ceiling" | "sit" | "stand" | "awake" => {
                    *walk = walk::begin();
                    walk.hud = false;
                    walk.rise(match name {
                        "ceiling" => 0.,
                        "sit" => 1.89,
                        "stand" => 2.86,
                        _ => walk::RISE,
                    });
                }
                "bed" => {
                    *walk = Walk {
                        position: Vec2::new(-1.92, 5.57),
                        yaw: 2.50,
                        pitch: -0.32,
                        hud: false,
                        ..default()
                    };
                }
                "canopy" => {
                    *walk = Walk {
                        position: Vec2::new(0., -5.),
                        pitch: 1.04,
                        hud: false,
                        ..default()
                    }
                }
                "sunset-path" => {
                    *walk = Walk {
                        light: walk::Light::Sunset,
                        lit: true,
                        position: Vec2::new(0., -5.23),
                        pitch: -0.10,
                        hud: false,
                        ..default()
                    }
                }
                "bedding" | "codex" | "phone" | "day-photo" | "treeline" | "west-crown"
                | "evening-pines" | "dusk-window" | "late-codex" => {
                    let (x, z, eye, yaw, pitch) = match name {
                        "bedding" => (-1.84, 6., 1.58, 2.36, -0.44),
                        "codex" | "late-codex" => (2.302, 0.316, 0.686, walk::LAPTOP_YAW, -0.357),
                        "phone" => (2.302, -0.073, 0.639, 1.29, -0.83),
                        "day-photo" => (0., 0.07, 1.51, -0.09, -0.04),
                        "treeline" | "evening-pines" => (0.25, -5.5, 1.55, -0.46, 0.322),
                        "west-crown" => (-2.74, -4.88, 1.55, 1.38, 0.43),
                        _ => (0., 0.38, 1.55, 0., 0.02),
                    };
                    let light = match name {
                        "evening-pines" => walk::Light::Sunset,
                        "dusk-window" | "late-codex" => walk::Light::Dusk,
                        _ => walk::Light::Day,
                    };
                    *walk = Walk {
                        position: Vec2::new(x, z),
                        eye,
                        yaw,
                        pitch,
                        hud: false,
                        light,
                        lit: light != walk::Light::Day,
                        ..default()
                    };
                }
                "monitor" => {
                    *walk = Walk {
                        position: Vec2::new(-2.51, 1.99),
                        yaw: 0.069,
                        pitch: -0.175,
                        hud: false,
                        ..default()
                    }
                }
                _ => {}
            }
        }
        for _ in 0..30 {
            app.update();
        }
        let frame = snapshot(&mut app, &handle);
        let rgb = frame.try_into_dynamic().unwrap().into_rgb8();
        assert_eq!(rgb.dimensions(), (SIZE.x, SIZE.y));
        rgb.save(format!("target/preview/{name}.png")).unwrap();
        assert!(rgb.pixels().any(|pixel| pixel[0] > 128));
        if matches!(
            name,
            "left"
                | "right"
                | "west"
                | "east"
                | "west-down"
                | "east-down"
                | "rear-west"
                | "rear-east"
                | "gap"
        ) {
            // The old cut-off hillside exposed large solid patches below the horizon.
            let mut detailed = 0;
            let mut green = 0;
            for x in (1240..2200).step_by(64) {
                for y in (384..1344).step_by(64) {
                    let (mut lo, mut hi) = (u8::MAX, 0);
                    for i in x..x + 64 {
                        for j in y..y + 64 {
                            let [r, g, b] = rgb.get_pixel(i, j).0;
                            lo = lo.min(g);
                            hi = hi.max(g);
                            green += i32::from(g > r && g > b);
                        }
                    }
                    detailed += i32::from(hi - lo > 6);
                }
            }
            println!("{name} detailed tiles {detailed}/225, green pixels {green}/921600");
            assert!(detailed > 190, "missing terrain in {name}");
            assert!(green > 69_120, "missing vegetation in {name}");
        }
        if name == "monitor" {
            // A cropped UV rectangle used to hide the blue taskbar.
            let blue = (1592..1920)
                .filter(|&x| {
                    let [r, _, b] = rgb.get_pixel(x, 779).0;
                    b.saturating_sub(r) > 77
                })
                .count();
            assert!(blue > 256, "check the monitor texture coordinates");
        }
        if matches!(name, "studio" | "evening" | "left") {
            let w = app.world_mut();
            let lit = name == "evening";
            let points = w
                .query::<&PointLight>()
                .iter(w)
                .filter(|lamp| lamp.intensity > 0.)
                .count();
            // Nine fixed lights, seven lanterns, pendant, stove and desk lamp.
            assert_eq!(points, if lit { 19 } else { 0 });
            let lamp = w.query::<&SpotLight>().single(w).unwrap();
            assert_eq!(lamp.intensity > 0., lit);
            assert_eq!(lamp.shadow_maps_enabled, lit);
        }
        if matches!(name, "loft" | "sunset") {
            let warmth: i64 = rgb
                .pixels()
                .map(|p| i64::from(p[0]) - i64::from(p[2]))
                .sum();
            if name == "loft" {
                sunset_warmth = warmth;
            } else {
                assert!(
                    warmth > sunset_warmth + 5 * i64::from(SIZE.x * SIZE.y),
                    "missing amber sunlight"
                );
            }
        }
        if matches!(name, "lounge" | "evening") {
            // Same view through the window at both times of day.
            // Average an area so that a single branch can't mask the sky.
            let red: u32 = (400..647)
                .map(|y| {
                    (1432..1648)
                        .map(|x| u32::from(rgb.get_pixel(x, y)[0]))
                        .sum::<u32>()
                })
                .sum();
            if name == "lounge" {
                daylight = red;
            } else {
                assert!(red * 2 < daylight, "landscape stayed bright at dusk");
            }
        }
        if matches!(name, "light" | "dark") {
            let w = app.world_mut();
            let spot = w.query::<&SpotLight>().single(w).unwrap();
            assert_eq!(spot.intensity > 0., name == "light");
            // Same desk patch in both frames, below the shade and above the HUD.
            let mut red = 0u32;
            for y in 928..1184 {
                for x in 1192..1816 {
                    red += u32::from(rgb.get_pixel(x, y)[0]);
                }
            }
            println!(
                "{name}: average desk red channel = {:.2}",
                red as f64 / (624. * 256.)
            );
            if name == "light" {
                light_on = red;
            } else {
                assert!(
                    red + 624 * 256 * 3 < light_on,
                    "no visible change on the desk"
                );
            }
        }
    }
    // Measure the warmed render loop, excluding PNG encoding and asset loading.
    *app.world_mut().resource_mut::<Walk>() = Walk::default();
    for _ in 0..15 {
        app.update();
    }
    rotate(&mut app, 1200);
    if std::env::var_os("CHESNOV_FILM").is_some() {
        record_garden(&mut app, &handle);
    }
}

// Start at the end of the opening. The final turn returns the camera to
// exactly the same heading before a second lap, without a teleport.
fn excursion() -> Vec<Walk> {
    let mut walk = walk::begin();
    walk.rise(walk::RISE);
    walk.hud = false;
    let start = walk.position;
    let heading = walk.yaw;
    let bedroom = [
        start,
        Vec2::new(-1.97, 6.1),
        Vec2::new(-1.97, 3.2),
        Vec2::new(0., 3.2),
    ];
    let outbound = bedroom.iter().chain(walk::TOUR);
    let mut frames = Vec::new();
    let turn_to = |w: &mut Walk, yaw: f32, frames: &mut Vec<Walk>| {
        for _ in 0..50 {
            let angle = yaw - w.yaw;
            let turn = angle.sin().atan2(angle.cos());
            if turn.abs() < 0.001 {
                break;
            }
            w.yaw += turn.clamp(-0.075, 0.075);
            frames.push(w.clone());
        }
    };
    for &dest in outbound.clone().chain(outbound.rev()) {
        for _ in 0..600 {
            let delta = dest - walk.position;
            if delta.length() < 0.026 {
                break;
            }
            let turn = (-delta.x).atan2(-delta.y) - walk.yaw;
            walk.yaw += turn.sin().atan2(turn.cos()).clamp(-0.075, 0.075);
            let dir = Mat2::from_angle(walk.yaw) * delta.normalize();
            walk.walk(dir, 1. / 60.);
            frames.push(walk.clone());
        }
        assert!(
            dest.distance(walk.position) < 0.026,
            "stopped at {} on the way to {dest}",
            walk.position
        );
        if dest.y < -23. || dest.y == -17.5 {
            turn_to(&mut walk, std::f32::consts::PI, &mut frames);
        }
    }
    turn_to(&mut walk, heading, &mut frames);
    frames
}

#[test]
fn film_visits_the_beach_and_returns_the_sandals() {
    use crate::{ambience::Surface, walk::Sandals};
    let route = excursion();
    for (a, b) in route.iter().zip(route.iter().cycle().skip(1)) {
        let (a, b) = (a.camera(), b.camera());
        assert!(
            a.translation.distance(b.translation) < 0.085,
            "jump between {a:?} and {b:?}"
        );
        assert!(a.rotation.angle_between(b.rotation) < 0.085);
    }
    assert_eq!(route[0].sandals, Sandals::Terrace);
    assert!(
        route
            .iter()
            .any(|w| w.sandals == Sandals::Worn && lake::pier(w.position))
    );
    assert_eq!(route.last().unwrap().sandals, Sandals::Terrace);
    for surface in [Surface::Wood, Surface::Tile, Surface::Sand] {
        assert!(
            route
                .iter()
                .any(|w| w.footfall.number != 0 && w.footfall.surface == surface),
            "missing {surface:?}"
        );
    }
}

fn after_opening() -> (App, Handle<Image>) {
    // Match startup, GPU warmup and asynchronous pipeline creation in the EXE.
    let (mut app, handle) = render_target(false, false, SIZE);
    app.insert_resource(walk::begin());
    app.world_mut().spawn(Window {
        visible: false,
        ..window()
    });
    app.add_systems(Update, walk::opening.before(present));
    pacing::install(&mut app);
    let deadline = Instant::now() + Duration::from_secs(90);
    while app.plugins_state() == PluginsState::Adding {
        assert!(Instant::now() < deadline);
        bevy::tasks::tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app.update();
    while app.world().resource::<Walk>().opening.is_some() {
        assert!(Instant::now() < deadline);
        app.update();
    }
    (app, handle)
}

#[test]
#[ignore = "two continuous round trips after the opening"]
fn measure_hike() {
    use std::fmt::Write;
    let (mut app, _target) = after_opening();
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::from_secs_f64(1. / 60.),
    ));
    let light = preview_light();
    if light != walk::Light::Day {
        // Use the normal lamp state and let the new lighting settle off the clock.
        let mut eye = app.world_mut().resource_mut::<Walk>();
        while eye.light != light {
            eye.next_light();
        }
        for _ in 0..48 {
            app.update();
        }
    }
    let eye = app.world().resource::<Walk>();
    assert_eq!(eye.light, light);
    println!("Hike {light:?}, lamp {}, {SIZE}", eye.lit);
    let route = excursion();
    let mut csv = String::from(
        "pass,frame,x,z,milliseconds,main_ms,render_ms,gpu_ms,pending,meshes,images\n",
    );
    let world = app.world_mut();
    let shore = world
        .query_filtered::<Entity, With<water::Shore>>()
        .single(world)
        .unwrap();
    let mut state = Vec::new();
    let samples = timings::measure(&mut app, route.len() * 2, |app, i| {
        let w = &route[i % route.len()];
        {
            let mut eye = app.world_mut().resource_mut::<Walk>();
            eye.position = w.position;
            eye.yaw = w.yaw;
            eye.sandals = w.sandals;
            eye.hud = false;
        }
        let world = app.world();
        assert!(world.get::<water::Shore>(shore).is_some());
        state.push((
            world.resource::<pacing::ShaderWarmup>().pending() as u8,
            world.resource::<Assets<Mesh>>().len(),
            world.resource::<Assets<Image>>().len(),
        ));
    });
    for (n, pass) in samples.chunks(route.len()).enumerate() {
        let mut frames = Vec::new();
        for (i, sample) in pass.iter().enumerate() {
            let (pending, meshes, images) = state[n * route.len() + i];
            let p = route[i].position;
            writeln!(
                csv,
                "{},{i},{:.4},{:.4},{},{pending},{meshes},{images}",
                n + 1,
                p.x,
                p.y,
                sample.csv()
            )
            .unwrap();
            frames.push(sample.frame);
        }
        println!("Pass {}", n + 1);
        report_intervals(&mut frames);
    }
    std::fs::write("target/hike.csv", csv).unwrap();
}

// Optional 60 Hz camera takes from the living room to the lake.
// Readbacks take several app updates. Keep time fixed for each frame.
fn record_garden(app: &mut App, handle: &Handle<Image>) {
    use bevy::time::TimeUpdateStrategy;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let cameras = excursion();
    ambience::tests::record("target/walk-film.pcm", &cameras, false);
    // Stream the full-resolution frames to FFmpeg to avoid a 30 GB temporary file.
    let mut encoder = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-n",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgb24",
            "-video_size",
            &format!("{}x{}", SIZE.x, SIZE.y),
            "-framerate",
            "30",
            "-i",
            "pipe:0",
            "-f",
            "s16le",
            "-ar",
            "24000",
            "-ac",
            "2",
            "-i",
            "target/walk-film.pcm",
            "-c:a",
            "pcm_s16le",
            "-vf",
            "scale=-2:1080:flags=lanczos:out_color_matrix=bt709:out_range=tv,format=yuv420p",
            "-color_primaries",
            "bt709",
            "-colorspace",
            "bt709",
            "-color_trc",
            "bt709",
            "-c:v",
            "libx264",
            "-threads",
            "8",
            "-preset",
            "veryfast",
            "-crf",
            "15",
            "target/walk-master.mkv",
        ])
        .stdin(Stdio::piped())
        .spawn()
        .expect("CHESNOV_FILM requires ffmpeg with libx264 on PATH");
    let mut out = encoder.stdin.take().unwrap();
    let start = Instant::now();
    for (frame, camera) in cameras.into_iter().enumerate().step_by(2) {
        let time = Duration::from_secs_f64(frame as f64 / 60.);
        app.insert_resource(TimeUpdateStrategy::ManualInstant(start + time));
        *app.world_mut().resource_mut::<Walk>() = camera;
        if frame == 0 {
            for _ in 0..42 {
                app.update();
            }
        }
        let rgb = snapshot(app, handle)
            .try_into_dynamic()
            .unwrap()
            .into_rgb8();
        assert_eq!(rgb.dimensions(), (SIZE.x, SIZE.y));
        out.write_all(rgb.as_raw()).unwrap();
    }
    drop(out);
    assert!(encoder.wait().unwrap().success(), "FFmpeg failed");
    // Reserve room for stereo audio and MP4 overhead in a decimal 10 MB budget.
    // Two-pass allocation lets the walk borrow bits from the static close-ups.
    let output = "target/walk.mp4";
    for pass in ["1", "2"] {
        let mut ff = Command::new("ffmpeg");
        ff.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-n",
            "-i",
            "target/walk-master.mkv",
            "-map",
            "0:v:0",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-threads",
            "8",
            "-pix_fmt",
            "yuv420p",
            "-b:v",
            "3300k",
            "-pass",
            pass,
            "-passlogfile",
            "target/walk-encode",
        ]);
        if pass == "1" {
            ff.args(["-an", "-f", "null", "-"]);
        } else {
            ff.args([
                "-map",
                "0:a:0",
                // The master already contains the game mix at playback level.
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-ar",
                "48000",
                "-ac",
                "2",
                "-movflags",
                "+faststart",
                output,
            ]);
        }
        assert!(ff.status().unwrap().success(), "video pass {pass} failed");
    }
    let bytes = std::fs::metadata(output).unwrap().len();
    println!("Garden clip: {bytes} bytes, 2560x1080 30 fps + stereo");
    assert!(bytes <= 10_000_000);
}

// Match the camera, time step, materials and draw distance. Reverse the order
// every other pair so an increase in temperature doesn't favour the first mode.
#[test]
#[ignore = "compare static and wind shaders"]
fn measure_wind() {
    use bevy::time::TimeUpdateStrategy;
    use std::fmt::Write;
    const N: usize = 180;
    let (mut app, handle) = loaded_offscreen();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 60.,
    )));
    let mut csv = String::from("view,pair,wind,frame_ms\n");
    for (view, position, pitch) in [
        ("terrace", Vec2::new(0., -5.62), -0.164),
        ("room", Walk::default().position, -0.095),
    ] {
        let mut sums = [0.; 2];
        for pair in 0..6 {
            for wind in [pair % 2 == 1, pair % 2 == 0] {
                *app.world_mut().resource_mut::<Walk>() = Walk {
                    position,
                    pitch,
                    wind,
                    hud: false,
                    ..default()
                };
                for _ in 0..32 {
                    app.update();
                }
                let world = app.world_mut();
                let total = world
                    .query::<&MeshMaterial3d<breeze::Moving>>()
                    .iter(world)
                    .count();
                assert!(total > 500);
                assert!(
                    world
                        .resource::<Assets<breeze::Moving>>()
                        .iter()
                        .all(|(_, material)| material.extension.wind == u32::from(wind))
                );
                let mut intervals = [0.; N];
                let start = Instant::now();
                let mut prev = start;
                for sample in &mut intervals {
                    app.update();
                    let now = Instant::now();
                    *sample = (now - prev).as_secs_f64() * 1000.;
                    prev = now;
                }
                let seconds = (prev - start).as_secs_f64();
                sums[usize::from(wind)] += seconds;
                println!(
                    "Wind {view} pair {} {wind}: {:.2} fps",
                    pair + 1,
                    N as f64 / seconds
                );
                for ms in intervals {
                    writeln!(&mut csv, "{view},{},{wind},{ms:.6}", pair + 1).unwrap();
                }
            }
        }
        let [off, on] = sums.map(|s| (6 * N) as f64 / s);
        println!(
            "Wind {view} off {off:.2} on {on:.2} fps, cost {:.3} ms ({:.2}%)",
            1000. / on - 1000. / off,
            (1. - on / off) * 100.
        );
    }
    std::fs::write("target/wind.csv", csv).unwrap();

    // Hold the view still and compare visible movement with the TAA noise floor.
    for (name, pitch) in [("grass", -0.585), ("boughs", 0.17)] {
        let mut changes = [0usize; 2];
        for wind in [false, true] {
            *app.world_mut().resource_mut::<Walk>() = Walk {
                wind,
                pitch,
                ..wallpaper()
            };
            for _ in 0..45 {
                app.update();
            }
            let a = snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            for _ in 0..62 {
                app.update();
            }
            let b = snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            assert_eq!(a.dimensions(), (SIZE.x, SIZE.y));
            assert_eq!(b.dimensions(), a.dimensions());
            changes[usize::from(wind)] = a
                .pixels()
                .zip(b.pixels())
                .filter(|(p, q)| p[1].abs_diff(q[1]) > 16)
                .count();
            if wind {
                a.save(format!("target/preview/{name}-a.png")).unwrap();
                b.save(format!("target/preview/{name}-b.png")).unwrap();
            }
        }
        let [still, moving] = changes;
        println!("Motion {name}: {still} pixels at rest, {moving} in wind");
        assert!(moving > still + 10_000, "check {name} animation");
    }
}

fn rotate(app: &mut App, frames: usize) {
    let mut intervals = Vec::with_capacity(frames);
    let start = Instant::now();
    let mut previous = start;
    for _ in 0..frames {
        app.world_mut()
            .resource_mut::<Walk>()
            .look(Vec2::new(std::f32::consts::TAU / 240., 0.));
        app.update();
        let now = Instant::now();
        intervals.push(now.duration_since(previous));
        previous = now;
    }
    let seconds = previous.duration_since(start).as_secs_f64();
    println!(
        "Offscreen {} frames in {seconds:.3}s, {:.1} frames/s",
        intervals.len(),
        intervals.len() as f64 / seconds
    );
    report_intervals(&mut intervals);
}

#[test]
#[ignore = "measure the room, terrace and canopy"]
fn measure_displays() {
    use walk::Light::*;
    let (mut app, handle) = loaded_offscreen();
    let (width, height) = (SIZE.x, SIZE.y);
    for light in [Sunset, Day, Dusk] {
        let mut walk = Walk {
            light,
            lit: light != Day,
            hud: false,
            ..default()
        };
        walk.walk(Vec2::X, 2.65 / 3.);
        walk.walk(Vec2::NEG_Y, 0.07 / 3.);
        walk.look(Vec2::new(-0.65, 0.015));
        *app.world_mut().resource_mut::<Walk>() = walk;
        for _ in 0..36 {
            app.update();
        }
        if light == Sunset {
            let world = app.world_mut();
            let Projection::Perspective(lens) = world
                .query_filtered::<&Projection, With<IsDefaultUiCamera>>()
                .single(world)
                .unwrap()
            else {
                panic!("expected perspective camera")
            };
            assert!((lens.aspect_ratio - width as f32 / height as f32).abs() < 0.001);
            assert!((lens.fov.to_degrees() - 66.).abs() < 0.001);
            assert!((world.resource::<UiScale>().0 - height as f32 / 1000.).abs() < 0.001);
            let frame = snapshot(&mut app, &handle);
            assert_eq!(frame.size(), UVec2::new(width, height));
            let rgb = frame.try_into_dynamic().unwrap().into_rgb8();
            assert!(rgb.pixels().any(|pixel| pixel[0] > 128));
            rgb.save(format!("target/preview/sunset-{width}x{height}.png"))
                .unwrap();
        }
        if light == Day {
            for (name, shot) in [
                ("forest", wallpaper()),
                ("west", side_view(-1., false)),
                ("east", side_view(1., false)),
                (
                    "cottage",
                    Walk {
                        position: Vec2::new(-1.45, 4.12),
                        yaw: -0.32,
                        pitch: -0.085,
                        hud: false,
                        ..default()
                    },
                ),
                (
                    "terrace",
                    Walk {
                        position: Vec2::new(0., -4.18),
                        yaw: 0.,
                        pitch: -0.11,
                        hud: false,
                        ..default()
                    },
                ),
            ] {
                *app.world_mut().resource_mut::<Walk>() = shot;
                for _ in 0..30 {
                    app.update();
                }
                snapshot(&mut app, &handle)
                    .try_into_dynamic()
                    .unwrap()
                    .into_rgb8()
                    .save(format!("target/preview/{name}-{width}x{height}.png"))
                    .unwrap();
            }
        }
        *app.world_mut().resource_mut::<Walk>() = Walk {
            light,
            lit: light != Day,
            ..default()
        };
        for _ in 0..18 {
            app.update();
        }
        if light == Day {
            snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8()
                .save(format!("target/preview/hud-{width}x{height}.png"))
                .unwrap();
        }
        println!("{width}x{height} {light:?}");
        rotate(&mut app, 240);
        if light == Day {
            for pitch in [-0.12, 0.8] {
                *app.world_mut().resource_mut::<Walk>() = Walk {
                    position: Vec2::new(0., -5.0),
                    pitch,
                    hud: false,
                    ..default()
                };
                for _ in 0..24 {
                    app.update();
                }
                println!("{width}x{height} terrace pitch={pitch}");
                rotate(&mut app, 240);
            }
        }
    }
}

#[test]
#[ignore = "A/B/C mod overlays on the same GPU, native target, same pose"]
fn measure_mod_frames() {
    use bevy::ecs::system::RunSystemOnce;
    use std::{fs, path::Path};
    let root = Path::new("target/mod-frame-test");
    fs::create_dir_all(root).unwrap();
    for id in ["reading", "reading-angle"] {
        fs::create_dir_all(root.join(id)).unwrap();
        fs::copy(
            format!("mods/{id}/mod.json"),
            root.join(id).join("mod.json"),
        )
        .unwrap();
    }
    fs::copy("mods/reading/die.glb", root.join("reading/die.glb")).unwrap();
    let ids: Vec<_> = (0..100).map(|i| format!("patch-{i}")).collect();
    for (i, id) in ids.iter().enumerate() {
        fs::create_dir_all(root.join(id)).unwrap();
        // Last override puts the phone back at its original angle.
        let yaw = if i == 99 { 73.9115556 } else { i as f64 };
        let m = serde_json::json!({"schema":1,"id":id,"edit":[{"target":"phone","yaw":yaw}]});
        fs::write(root.join(id).join("mod.json"), m.to_string()).unwrap();
    }
    let (mut app, handle) = loaded_offscreen();
    *app.world_mut().resource_mut::<Walk>() = Walk {
        position: Vec2::new(2.99, 0.68),
        yaw: walk::LAPTOP_YAW,
        pitch: -0.55,
        hud: false,
        ..default()
    };
    for _ in 0..55 {
        app.update();
    }
    let base_parts = {
        let w = app.world_mut();
        w.query::<&world::Object>().iter(w).count()
    };
    let mut samples = [vec![], vec![], vec![]];
    let mut reloads = [vec![], vec![], vec![]];
    let orders = [
        "[]".to_owned(),
        serde_json::to_string(&ids).unwrap(),
        r#"["reading-angle","reading"]"#.to_owned(),
    ];
    let labels = ["base", "100-overlays", "reading"];
    let mut saved = [false; 3];
    for index in [0, 1, 2, 1, 2, 0, 2, 0, 1, 0, 2, 1] {
        fs::write(root.join("load-order.json"), &orders[index]).unwrap();
        let w = app.world_mut();
        w.insert_resource(world::Live::benchmark(root.into()));
        w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F5);
        let start = Instant::now();
        w.run_system_once(world::reload).unwrap();
        let enqueue = start.elapsed().as_secs_f64() * 1000.;
        w.resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::F5);
        let mut worst = 0_f64;
        while app.world().resource::<world::Live>().message.is_empty() {
            let frame = Instant::now();
            app.update();
            worst = worst.max(frame.elapsed().as_secs_f64() * 1000.);
            assert!(start.elapsed() < Duration::from_secs(3));
        }
        let total = start.elapsed().as_secs_f64() * 1000.;
        println!(
            "F5 {} queued={enqueue:.3} applied={total:.3} longest_update={worst:.3}",
            labels[index]
        );
        reloads[index].push(total);
        let w = app.world_mut();
        assert!(
            w.resource::<world::Live>()
                .message
                .contains("Сцена обновлена")
        );
        if index == 0 {
            w.remove_resource::<world::Live>();
        }
        for _ in 0..24 {
            app.update();
        }
        let w = app.world_mut();
        let mut query = w.query::<(&world::Object, &GlobalTransform)>();
        // The reading mod adds one die, one notebook and one plant.
        assert_eq!(
            query.iter(w).count(),
            base_parts + if index == 2 { 3 } else { 0 }
        );
        let phone = query.iter(w).find(|(k, _)| k.0 == "phone").unwrap().1;
        let expected = if index == 2 { 108.0 } else { 73.91156_f32 };
        assert!(
            phone
                .rotation()
                .angle_between(Quat::from_rotation_y(expected.to_radians()))
                < 0.002
        );
        if !saved[index] {
            let img = snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            assert_eq!(img.dimensions(), SIZE.into());
            img.save(format!("target/preview/mod-{}.png", labels[index]))
                .unwrap();
            saved[index] = true;
        }
        for _ in 0..10 {
            app.update();
        }
        let mut start = Instant::now();
        for _ in 0..150 {
            app.update();
            let now = Instant::now();
            samples[index].push((now - start).as_secs_f64() * 1000.);
            start = now;
        }
    }
    let mut csv = String::from("case,frame,ms\n");
    for (i, frames) in samples.iter_mut().enumerate() {
        for (frame, ms) in frames.iter().enumerate() {
            csv.push_str(&format!("{},{frame},{ms:.5}\n", labels[i]));
        }
        frames.sort_by(f64::total_cmp);
        let mean = frames.iter().sum::<f64>() / frames.len() as f64;
        println!(
            "SCENE {} mean={mean:.3} fps={:.2} p50={:.3} p95={:.3} p99={:.3} reload_ms={:?}",
            labels[i],
            1000. / mean,
            frames[300],
            frames[570],
            frames[594],
            reloads[i]
        );
    }
    fs::write("target/preview/mod-frames.csv", csv).unwrap();
}

#[test]
#[ignore = "start with an external GLB, edit live, roll back and remove a support"]
fn check_live_profile() {
    use bevy::ecs::system::RunSystemOnce;
    use std::{fs, path::Path};
    let root = Path::new("target/live-profile");
    fs::create_dir_all(root.join("reading")).unwrap();
    let order = root.join("load-order.json");
    fs::write(&order, "\u{feff}[\"reading\"]").unwrap();
    for file in ["mod.json", "die.glb"] {
        fs::copy(
            Path::new("mods/reading").join(file),
            root.join("reading").join(file),
        )
        .unwrap();
    }
    let file = root.join("layout.json");
    let source = fs::read_to_string("assets/world/layout.json").unwrap();
    fs::write(&file, &source).unwrap();
    let mut profile = world::Live::benchmark(root.into());
    profile.path = Some(file.clone());
    let (mut app, _) = loaded_profile(Some(profile), SIZE);
    fn find(app: &mut App, id: &str) -> Option<Entity> {
        let w = app.world_mut();
        w.query::<(Entity, &world::Object)>()
            .iter(w)
            .find_map(|(e, name)| (name.0 == id).then_some(e))
    }
    let die = find(&mut app, "reading/die").unwrap();
    let phone = find(&mut app, "phone").unwrap();
    let table = find(&mut app, "table").unwrap();
    // Asset readiness precedes the first full-scene pipeline compilation.
    let warmup = Instant::now();
    for _ in 0..32 {
        app.update();
    }
    println!("Initial frames + pipeline warmup {:?}", warmup.elapsed());
    let start = Instant::now();
    let until = start + Duration::from_secs(8);
    fs::write(&file, "{").unwrap();
    while !app
        .world()
        .resource::<world::Live>()
        .message
        .contains("Ошибка")
    {
        assert!(
            Instant::now() < until,
            "{} at {:?}",
            app.world().resource::<world::Live>().message,
            app.world().resource::<Time<Real>>().elapsed()
        );
        app.update();
    }
    assert_eq!(find(&mut app, "reading/die"), Some(die));
    // Add a temporary table. Place the phone there and remove the table.
    let mut json: serde_json::Value = serde_json::from_str(&source).unwrap();
    json.as_array_mut().unwrap().push(serde_json::json!({
        "id":"spare","model":"furniture/coffee-table","at":[0.,0.,1.],"yaw":0,
        "body":{"mode":"slide","surface":true,"size":[0.94,0.4641,1.64],"kg":25}
    }));
    fs::write(&file, json.to_string()).unwrap();
    while find(&mut app, "spare").is_none() {
        assert!(
            Instant::now() < until,
            "{} at {:?}",
            app.world().resource::<world::Live>().message,
            app.world().resource::<Time<Real>>().elapsed()
        );
        app.update();
    }
    let extra = find(&mut app, "spare").unwrap();
    app.world_mut().entity_mut(phone).insert(ChildOf(extra));
    fs::write(&file, &source).unwrap();
    while find(&mut app, "spare").is_some() {
        assert!(
            Instant::now() < until,
            "{} at {:?}",
            app.world().resource::<world::Live>().message,
            app.world().resource::<Time<Real>>().elapsed()
        );
        app.update();
    }
    assert_eq!(app.world().get::<ChildOf>(phone).unwrap().parent(), table);
    fs::write(order, "[]").unwrap();
    let w = app.world_mut();
    w.resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::F5);
    w.run_system_once(world::reload).unwrap();
    w.resource_mut::<ButtonInput<KeyCode>>().reset(KeyCode::F5);
    while find(&mut app, "reading/die").is_some() {
        assert!(
            Instant::now() < until,
            "{} at {:?}",
            app.world().resource::<world::Live>().message,
            app.world().resource::<Time<Real>>().elapsed()
        );
        app.update();
    }
    assert_eq!(find(&mut app, "phone"), Some(phone));
    assert_eq!(find(&mut app, "table"), Some(table));
    println!("Three edits + F5 {:?}", start.elapsed());
}
