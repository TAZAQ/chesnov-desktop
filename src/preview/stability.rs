//! Frame-to-frame stability of interiors and lake reflections under TAA jitter.
use super::*;
use std::fmt::Write;

#[test]
#[ignore = "inspect fixed interiors and both sides of each entrance with subpixel jitter"]
fn check_surfaces() {
    // Aim at the thickness of the frame, where the trim used to share the
    // wall's cut face. Eye and target heights here are relative to the floor.
    let views = [
        ("bedroom", [-1.22, 3.91, 1.55], [-2.556, 1.83, 5.135]),
        ("bedroom-top", [-1.22, 3.91, 1.55], [-2.0, 2.37, 5.135]),
        ("bedroom-out", [-2.13, 6.27, 1.55], [-1.428, 1.67, 5.135]),
        ("terrace", [0.30, -0.55, 1.55], [-1.45, 1.57, -2.0]),
        ("terrace-out", [-0.30, -3.49, 1.55], [1.45, 1.66, -2.0]),
        ("kitchen", [-11.8, -5.05, 1.55], [-13.07, 1.83, -6.12]),
        ("kitchen-out", [-14.04, -5.95, 1.55], [-13.07, 1.71, -4.88]),
        ("bath", [5.36, -3.34, 1.55], [6.57, 1.79, -4.34]),
        ("bath-out", [7.82, -4.10, 1.55], [6.57, 1.72, -3.1]),
        ("shower", [8.14, -3.99, 1.55], [9.57, 1.63, -3.36]),
        ("shower-out", [10.78, -3.38, 1.55], [9.57, 1.65, -4.38]),
        ("steam", [8.11, -3.82, 1.55], [8.91, 1.57, -2.52]),
        ("steam-out", [8.81, -1.52, 1.55], [7.89, 1.8, -2.52]),
        ("bookcase", [2.35, 7.24, 1.55], [3.45, 0.79, 8.49]),
        ("bay", [3.89, 7.32, 1.16], [4.50, 2.38, 6.0]),
        ("lamp", [4.19, 6.98, 1.04], [4.11, 1.32, 6.34]),
        ("bed-lamp", [-3.61, 6.14, 1.04], [-3.988, 1.32, 5.66]),
    ];
    let size = preview_size();
    let (mut app, handle) = loaded_profile(None, size);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ));
    let out = std::path::Path::new("target/surfaces");
    std::fs::create_dir_all(out).unwrap();
    let mut csv = String::from("view,pixels,range16,range32,max_range\n");
    let mut unstable = Vec::new();
    for (name, [x, z, eye], target) in views {
        let mut walk = Walk {
            position: Vec2::new(x, z),
            eye,
            hud: false,
            wind: false,
            ..default()
        };
        let direction = Vec3::from_array(target) - Vec3::new(x, eye, z);
        walk.yaw = (-direction.x).atan2(-direction.z);
        walk.pitch = direction.y.atan2(direction.xz().length());
        *app.world_mut().resource_mut::<Walk>() = walk;
        for _ in 0..28 {
            app.update();
        }
        let side = size.y / 3;
        let pixels = (side * side) as usize;
        let mut low = vec![255; pixels];
        let mut high = vec![0; pixels];
        for i in 0..8 {
            // Vary readback cadence to avoid always sampling the same TAA phase.
            for _ in 0..i % 3 {
                app.update();
            }
            let frame = snapshot(&mut app, &handle).try_into_dynamic().unwrap();
            let patch = frame.crop_imm((size.x - side) / 2, (size.y - side) / 2, side, side);
            let luma = patch.to_luma8();
            for (p, &v) in luma.as_raw().iter().enumerate() {
                low[p] = low[p].min(v);
                high[p] = high[p].max(v);
            }
            if i == 0 {
                frame
                    .to_rgb8()
                    .save(out.join(format!("{name}.png")))
                    .unwrap();
            }
        }
        for (hi, lo) in high.iter_mut().zip(low) {
            *hi -= lo;
        }
        let changed = |limit| high.iter().filter(|&&d| d >= limit).count();
        // A handful of edges can still shimmer with temporal shadows. A
        // competing surface changes a whole patch even with the clock stopped.
        if changed(32) * 200 > pixels {
            unstable.push(name);
        }
        let peak = high.iter().max().unwrap();
        writeln!(
            csv,
            "{name},{pixels},{},{},{peak}",
            changed(16),
            changed(32)
        )
        .unwrap();
        image::GrayImage::from_raw(side, side, high)
            .unwrap()
            .save(out.join(format!("{name}-variation.png")))
            .unwrap();
    }
    print!("{csv}");
    std::fs::write(out.join("variation.csv"), csv).unwrap();
    assert!(
        unstable.is_empty(),
        "over 0.5% changed by 32/255 or more: {unstable:?}"
    );
}

// Render consecutive frames. Waiting for each readback separately would let
// temporal filters converge on a stationary camera between steps.
#[test]
#[ignore = "check for one-frame flashes in the moving lake reflection"]
fn check_reflections() {
    use bevy::time::TimeUpdateStrategy;
    const N: usize = 35;
    let (mut app, handle) = loaded_offscreen();
    app.insert_resource(Time::<Virtual>::default());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 60.,
    )));
    let out = std::path::Path::new("target/reflections");
    std::fs::create_dir_all(out).unwrap();
    let mut csv = String::from("view,samples,bright32,dark32,peak,mean_change,travel_change\n");
    let mut unstable = Vec::new();
    // Fixed water-only patches exclude sand, boat bows and the skyline.
    for (name, x, z, yaw, pitch, left) in [
        ("rocks", -5.06, -17.20, -1.06, -0.162, 1280),
        ("boats", -6.42, -17.10, 0.747, -0.110, 1490),
        ("pier", -2.50, -21.30, 0.126, -0.098, 1460),
    ] {
        *app.world_mut().resource_mut::<Walk>() = Walk {
            position: Vec2::new(x, z),
            light: preview_light(),
            yaw,
            pitch,
            hud: false,
            ..default()
        };
        for _ in 0..29 {
            app.update();
        }
        let (send, receive) = std::sync::mpsc::channel();
        for i in 0..N {
            app.world_mut().resource_mut::<Walk>().position.y = z - (i + 1) as f32 * 0.028;
            let send = send.clone();
            app.world_mut()
                .spawn(Screenshot::image(handle.clone()))
                .observe(move |event: On<ScreenshotCaptured>| {
                    let frame = event.image.clone().try_into_dynamic().unwrap();
                    let patch = frame.crop_imm(left, 698, 640, 96);
                    if i == 11 {
                        frame
                            .to_rgb8()
                            .save(out.join(format!("{name}.png")))
                            .unwrap();
                    }
                    send.send((i, patch.to_luma8().into_raw())).unwrap();
                });
            app.update();
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        let mut frames = vec![vec![]; N];
        // Freeze waves while draining the last readbacks. GPU latency must
        // not affect the wind phase at the next viewpoint.
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        for _ in 0..N {
            let (i, patch) = loop {
                if let Ok(frame) = receive.try_recv() {
                    break frame;
                }
                assert!(Instant::now() < deadline, "missing {name} reflection");
                app.update();
            };
            frames[i] = patch;
        }
        app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        let (mut bright, mut dark, mut peak, mut sum) = (0, 0, 0, 0);
        for t in frames.windows(3) {
            for ((&a, &b), &c) in t[0].iter().zip(&t[1]).zip(&t[2]) {
                // A moving edge may steadily brighten or darken. Count only
                // a one-frame excursion past *both* neighbouring samples.
                let flash = b.saturating_sub(a.max(c));
                let dip = a.min(c).saturating_sub(b);
                bright += usize::from(flash >= 32);
                dark += usize::from(dip >= 32);
                peak = peak.max(flash).max(dip);
                sum += u32::from(a.abs_diff(b));
            }
        }
        let samples = (N - 2) * frames[0].len();
        let change = sum as f32 / samples as f32;
        // Dark water and mist attenuate motion. Compare the whole stride
        // with a single frame instead of assuming a fixed minimum brightness.
        let travel = frames[0]
            .iter()
            .zip(&frames[N - 1])
            .map(|(&a, &b)| u32::from(a.abs_diff(b)))
            .sum::<u32>() as f32
            / frames[0].len() as f32;
        writeln!(
            csv,
            "{name},{samples},{bright},{dark},{peak},{change:.3},{travel:.3}"
        )
        .unwrap();
        if (bright + dark) * 50_000 > samples || travel <= 2. * change {
            unstable.push(name);
        }
    }
    print!("{csv}");
    std::fs::write(out.join("flashes.csv"), csv).unwrap();
    assert!(
        unstable.is_empty(),
        "flickering or frozen reflections: {unstable:?}"
    );
}

#[test]
#[ignore = "check the sand seam in the gazebo shadow at 3440 x 1440"]
fn sand_in_shadow() {
    use image::GenericImageView;

    let (mut app, handle) = loaded_offscreen();
    *app.world_mut().resource_mut::<Walk>() = Walk {
        position: Vec2::new(-11.42, -14.26),
        yaw: 2.43,
        pitch: 0.05,
        hud: false,
        wind: false,
        ..default()
    };
    for _ in 0..28 {
        app.update();
    }
    let frame = snapshot(&mut app, &handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8();
    // Both strips lie in the same shadow, just below the lantern. Average
    // across the grains on either side of the opaque/transparent boundary.
    let green = |y| {
        frame
            .view(1140, y, 140, 20)
            .pixels()
            .map(|(_, _, p)| u32::from(p[1]))
            .sum::<u32>() as f32
            / (140. * 20.)
    };
    let (edge, sand) = (green(1316), green(1368));
    let contrast = (edge - sand).abs() / sand;
    println!("Sand fringe {edge:.1}, opaque sand {sand:.1}, contrast {contrast:.3}");
    assert!((60.0..145.0).contains(&sand), "expected sand in shade");
    assert!(contrast < 0.06, "sand seam under the gazebo");
}
