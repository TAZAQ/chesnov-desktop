use super::*;
use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};
use std::time::Duration;

fn aim(w: &mut Walk, from: Vec2, at: Vec3) {
    aim_at_height(w, from, walk::EYE, at);
}

fn aim_at_height(w: &mut Walk, from: Vec2, eye: f32, at: Vec3) {
    w.position = from;
    w.eye = eye;
    w.hud = false;
    let d = at - w.camera().translation;
    w.yaw = yaw(d.xz());
    w.pitch = d.y.atan2(d.xz().length());
}

fn approach(seat: Seat) -> (Vec2, &'static str) {
    let at = seat.pose.translation;
    if at.x > 6.5 {
        if at.z < -2.52 {
            (Vec2::new(8.09, -3.65), "foyer-bench")
        } else {
            (Vec2::new(9.78, -1.77), "steam-bench")
        }
    } else if at.x > 0. {
        (Vec2::new(3.47, 6.99), "library")
    } else if at.z > -4. {
        (Vec2::new(-16.29, -3.47), "kitchen-bench")
    } else {
        (
            at.xz() - Vec2::Y * 1.10,
            if at.x < -15. {
                "dining-left"
            } else {
                "dining-right"
            },
        )
    }
}

#[test]
fn all_seats_reachable_and_exits_clear() {
    let mut w = Walk::default();
    assert_eq!(w.room.seats.len(), 13);
    for s in w.room.seats.clone() {
        let center = s.pose.translation;
        let from = match s.kind {
            Kind::Sofa => Vec2::new(0., 6.44),
            Kind::Sunbed => center.xz() - Vec2::X * 1.15,
            Kind::Office => Vec2::new(-1.35, 1.74),
            Kind::Lounge if center.z < 0. => Vec2::new(3.12, 0.05),
            Kind::Lounge => Vec2::new(3.15, -0.07),
            Kind::Bench(_) => aisle(0., 0.94),
            Kind::Fixed(_) => approach(s).0,
        };
        assert!(w.room.clear(from), "{from:?}");
        aim(
            &mut w,
            from,
            center + Vec3::Y * if s.kind == Kind::Sunbed { 0.36 } else { 0.49 },
        );
        let Some(Action::Sit(got)) = w.action() else {
            panic!("no seat at {center:?}")
        };
        assert_eq!(s.pose, got.pose);
        if s.kind == Kind::Office {
            let dock = s.dock(&w).unwrap();
            w.ball_at = dock.translation + Vec3::Y * 0.12;
            assert!(s.dock(&w).is_none());
            w.ball_at = Vec3::ZERO;
            let mut out = s;
            out.pose.translation.z = -3.48;
            assert!(out.dock(&w).is_some());
        }
        let mut r = Rest {
            chair: Some(s),
            start: View::read(&w),
            phase: Phase::Seated,
            head: Vec2::ZERO,
            elapsed: 0.,
            destination: None,
            ride: default(),
            speed: 0.,
            leave: false,
            stuck: false,
        };
        r.ask_exit(s, &w);
        let Phase::Leaving { exit, .. } = r.phase else {
            panic!("trapped at {center:?}")
        };
        assert!(w.room.clear(exit), "{center:?} -> {exit:?}");
        w.ball_at = center + Vec3::Y * 0.62;
        assert!(matches!(w.action(), Some(Action::Occupied)));
        w.ball_at = Vec3::ZERO;
    }
}

#[test]
fn office_route_avoids_the_ball_and_stops_if_blocked() {
    let mut w = Walk::default();
    let mut s = *w
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Office)
        .unwrap();
    let target = s.dock(&w).unwrap().translation;
    s.pose.translation = Vec3::new(0., 0., -3.48);
    w.ball_at = Vec3::new(0., 0.12, -2.);
    let path = s.route(&w, target.xz()).expect("open side of terrace door");
    let mut last = s.pose.translation.xz();
    for &p in path.iter().rev() {
        assert!(s.passage(&w, last, p));
        last = p;
    }
    assert_eq!(last, target.xz());
    w.room.solids.push((
        Body::fixed([3.2, 1.8, 0.12]),
        Transform::from_xyz(0., 0., -2.),
    ));
    assert!(s.route(&w, target.xz()).is_none());
}

#[test]
fn standing_starts_above_110_and_respects_an_occupied_chair() {
    let mut w = Walk::default();
    let seat = *w
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Office)
        .unwrap();
    let desk = w.room.desk.unwrap();
    aim(&mut w, Vec2::new(-1.37, 1.53), desk.monitor());
    let raise = |w: &mut Walk, h: f32| {
        let d = w.room.desk.as_mut().unwrap();
        d.pose.translation.y += h - d.height();
    };
    raise(&mut w, 1.10);
    w.work_at_desk();
    assert!(!w.working() && !w.can_work_standing());
    raise(&mut w, 1.101);
    assert!(w.can_work_standing());
    w.ball_at = seat.pose.translation + Vec3::Y * 0.61;
    w.work_at_desk();
    assert!(!w.working() && w.work_blocked);
    w.ball_at = Vec3::new(-2.66, 0.12, 1.84);
    w.work_at_desk();
    assert!(w.working() && !w.work_blocked);
}

#[test]
#[ignore = "exercise standing with the shipped desk, chair and display"]
fn check_standing() {
    use KeyCode::*;
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.world_mut().spawn(crate::preview::window());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    let office = |app: &App| {
        *walk(app)
            .room
            .seats
            .iter()
            .find(|s| s.kind == Kind::Office)
            .unwrap()
    };
    let start = office(&app);
    let desk = walk(&app).room.desk.unwrap();
    let front = Vec2::new(-1.37, 1.53);
    let check = |app: &mut App| {
        let w = walk(app);
        assert!(
            w.working() && w.room.clear(w.position) && w.zoom > 0.999,
            "station {:?} eye={} zoom={} blocked={}",
            w.position,
            w.eye,
            w.zoom,
            w.work_blocked
        );
        assert!((w.eye - walk::EYE).abs() < 0.001);
        assert!(
            w.camera()
                .forward()
                .dot((w.room.desk.unwrap().monitor() - w.camera().translation).normalize())
                > 0.999
        );
        check_screen(app);
    };
    // Inspect from the right, with the worktop at each travel limit.
    let side = |app: &mut App, name: &str| {
        let desk = walk(app).room.desk.unwrap();
        let target = desk.pose.transform_point(Vec3::new(1.09, 0.731, 0.524));
        let mut cam = app.world_mut().resource_mut::<Walk>();
        let from = target + Vec3::new(0.253, 0.018, 0.086);
        aim_at_height(&mut cam, from.xz(), from.y, target);
        shot(app, &handle, name);
    };
    at(&mut app, front, desk.monitor());
    press(&mut app, KeyF);
    frames(&mut app, 3);
    assert!(walk(&app).rest.is_none());
    panel_key(&mut app, Digit1);
    frames(&mut app, 98);
    side(&mut app, "mount-low");
    at(&mut app, front, desk.monitor());
    panel_key(&mut app, Digit3);
    frames(&mut app, 245);
    side(&mut app, "mount-high");

    at(&mut app, front, desk.monitor());
    press(&mut app, KeyF);
    for _ in 0..103 {
        app.update();
        let w = walk(&app);
        assert!(
            w.room.clear(w.position),
            "approach blocked at {:?}",
            w.position
        );
    }
    check(&mut app);
    assert!(
        office(&app)
            .pose
            .translation
            .distance(start.pose.translation)
            > 0.5
    );
    shot(&mut app, &handle, "standing-monitor");
    press(&mut app, KeyF);
    frames(&mut app, 16);
    assert!(walk(&app).rest.is_none() && walk(&app).zoom == 0.);
    press(&mut app, KeyF);
    frames(&mut app, 23);
    check(&mut app);
    press(&mut app, KeyS);
    frames(&mut app, 16);
    assert!(walk(&app).rest.is_none() && walk(&app).zoom == 0.);
    // Start over seated, raise the desktop, then rise straight to the display.
    at(&mut app, front, desk.monitor());
    panel_key(&mut app, Digit2);
    frames(&mut app, 171);
    *app.world_mut().get_mut::<Transform>(start.id).unwrap() = start.pose;
    at(
        &mut app,
        Vec2::new(-1.35, 1.74),
        Vec3::new(-2.9, 0.66, 1.22),
    );
    press(&mut app, KeyE);
    frames(&mut app, 34);
    press(&mut app, KeyF);
    frames(&mut app, 80);
    assert!(walk(&app).zoom > 0.99 && !walk(&app).working());
    panel_key(&mut app, Digit3);
    frames(&mut app, 171);
    press(&mut app, KeyF);
    frames(&mut app, 71);
    check(&mut app);
    panel_key(&mut app, Digit2);
    frames(&mut app, 19);
    check(&mut app);
    frames(&mut app, 47);
    assert!(walk(&app).room.desk.unwrap().height() < 1.10);
    assert!(
        walk(&app).rest.is_none()
            && walk(&app).zoom == 0.
            && walk(&app).room.clear(walk(&app).position)
    );
}

#[test]
#[ignore = "exercise the office chair's fabric LOD"]
fn check_chair_weave() {
    use bevy::{camera::visibility::VisibleEntities, gltf::GltfMaterialName};

    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    let seat = walk(&app)
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Office)
        .unwrap()
        .id;
    let center = Vec3::new(-0.49, 0., 4.22);
    *app.world_mut().get_mut::<Transform>(seat).unwrap() = Transform::from_translation(center)
        .with_rotation(Quat::from_rotation_y(std::f32::consts::PI + 0.56));
    app.world_mut().resource_mut::<Walk>().wind = false;
    // Sample the 4-6 px fade at backrest height, then return to the standing view.
    for (distance, eye, expected) in [
        (0.45, 0.82, (2, 0)),
        (1., 0.82, (2, 1)),
        (8.95, walk::EYE, (0, 1)),
    ] {
        aim_at_height(
            &mut app.world_mut().resource_mut::<Walk>(),
            Vec2::new(center.x, center.z - distance),
            eye,
            center + Vec3::Y * 0.65,
        );
        frames(&mut app, 5);
        let world = app.world_mut();
        // ViewVisibility can also be set by other views, including shadows.
        let meshes = world
            .query_filtered::<&VisibleEntities, With<IsDefaultUiCamera>>()
            .single(world)
            .unwrap();
        let mut visible = (0, 0);
        for mat in meshes
            .iter(std::any::TypeId::of::<Mesh3d>())
            .filter_map(|&id| world.get::<GltfMaterialName>(id))
        {
            match mat.0.as_str() {
                "Chair warp" | "Chair weft" => visible.0 += 1,
                "Chair weave" => visible.1 += 1,
                _ => {}
            }
        }
        assert_eq!(visible, expected, "camera offset {distance}");
    }

    // Hold the original distant three-quarter view. Measure temporal
    // brightness range inside the backrest, away from the frame and badge.
    frames(&mut app, 40);
    let mut bounds = [(255_u8, 0_u8); 20 * 32];
    for i in 0..10 {
        if i % 2 == 0 {
            app.update();
        }
        let patch = crate::preview::snapshot(&mut app, &handle)
            .try_into_dynamic()
            .unwrap()
            .crop_imm(1692, 675, 20, 32)
            .to_luma8();
        for ((lo, hi), value) in bounds.iter_mut().zip(patch.as_raw()) {
            *lo = (*lo).min(*value);
            *hi = (*hi).max(*value);
        }
    }
    let spread = bounds
        .iter()
        .map(|(lo, hi)| f32::from(hi - lo))
        .sum::<f32>()
        / bounds.len() as f32;
    assert!(spread < 5., "backrest shimmer {spread} levels");
}

#[test]
fn window_frames_and_terrace_bounds() {
    for r in [0.375, 0.52] {
        assert!(chair_inside(Vec2::new(0., -2.), r));
        assert!(chair_inside(Vec2::new(2., -3.5), r));
        assert!(!chair_inside(Vec2::new(1.47, -2.), r));
        assert!(!chair_inside(Vec2::new(0., -5.77), r));
    }
}

#[test]
fn monitor_fits_even_on_a_narrow_window() {
    let mut w = Walk::default();
    let seat = *w
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Office)
        .unwrap();
    let at = seat.dock(&w).unwrap();
    seated(seat, at, Vec2::ZERO, true, &w).apply(&mut w);
    let corners = w.room.desk.unwrap().framing(w.camera().translation);
    let size = crate::preview::SIZE.as_vec2();
    for aspect in [1., 1.6, 16. / 9., size.x / size.y, 32. / 9.] {
        let coverage = corners / Vec2::new(aspect, 1.) / (w.lens(aspect) * 0.5).tan();
        assert!(
            coverage.max_element() <= 0.861 && coverage.max_element() > 0.82,
            "{coverage:?}"
        );
    }
}

fn frames(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}
fn press(app: &mut App, key: KeyCode) {
    let w = app.world_mut();
    w.resource_mut::<ButtonInput<KeyCode>>().press(key);
    w.run_system_once(crate::input).unwrap();
    if key == KeyCode::KeyE {
        w.run_system_once(crate::handling::drag).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>()
            .clear_just_pressed(key);
    }
    w.resource_mut::<ButtonInput<KeyCode>>().release(key);
    if key == KeyCode::KeyE {
        w.run_system_once(crate::handling::drag).unwrap();
    }
}
fn hold(app: &mut App, key: KeyCode, n: usize) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    frames(app, n);
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(key);
}
fn shot(app: &mut App, handle: &Handle<Image>, name: &str) {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    frames(app, 8);
    let image = crate::preview::snapshot(app, handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8();
    assert_eq!(image.dimensions(), crate::preview::SIZE.into());
    image.save(format!("target/preview/{name}.png")).unwrap();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    frames(app, 2);
}
fn at(app: &mut App, from: Vec2, target: Vec3) {
    aim(&mut app.world_mut().resource_mut::<Walk>(), from, target);
    frames(app, 5);
}
fn walk(app: &App) -> &Walk {
    app.world().resource::<Walk>()
}

fn check_screen(app: &mut App) {
    let desk = walk(app).room.desk.unwrap();
    let w = app.world_mut();
    let (cam, t) = w
        .query_filtered::<(&Camera, &GlobalTransform), With<IsDefaultUiCamera>>()
        .single(w)
        .unwrap();
    for x in [-0.39861, 0.39861] {
        for y in [-0.16686, 0.16686] {
            let uv = cam
                .world_to_viewport(t, desk.monitor() + Vec3::new(x, y, 0.0447))
                .unwrap();
            let relative = uv / crate::preview::SIZE.as_vec2();
            assert!(
                relative.min_element() > 0.049 && relative.max_element() < 0.951,
                "screen at {uv:?}, height {}",
                desk.extension()
            );
        }
    }
}

fn panel_key(app: &mut App, key: KeyCode) {
    let w = app.world_mut();
    w.resource_mut::<ButtonInput<KeyCode>>().press(key);
    w.run_system_once(crate::lift::drive).unwrap();
    w.resource_mut::<ButtonInput<KeyCode>>().release(key);
}
fn track_lift(app: &mut App) {
    for key in [KeyCode::PageUp, KeyCode::PageDown] {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        for i in 0..164 {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1. / 20.,
            )));
            app.update();
            if i % 4 == 0 {
                // Capture and minimization can interleave zero-time frames.
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
                app.update();
            }
            check_screen(app);
        }
        let expected = if key == KeyCode::PageUp { 1.2 } else { 0.6 };
        assert!((walk(app).room.desk.unwrap().height() - expected).abs() < 0.001);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(key);
    }
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    frames(app, 8);
}

#[test]
#[ignore = "sunbed E interaction, beach props and evening light"]
fn check_beach() {
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.world_mut().spawn(crate::preview::window());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    let sunbed = *walk(&app)
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Sunbed)
        .unwrap();
    let center = sunbed.pose.translation;
    let from = center.xz() - Vec2::X * 1.15;
    at(&mut app, from, center + Vec3::Y * 0.36);
    assert_eq!(walk(&app).furniture_hint(), Some("E   Лечь на шезлонг"));
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 44);
    let w = walk(&app);
    assert!(matches!(
        w.rest.as_ref().map(|r| &r.phase),
        Some(Phase::Seated)
    ));
    assert!(w.camera().forward().z < -0.9);
    assert!((w.camera().translation.y - center.y - 0.98).abs() < 0.02);
    shot(&mut app, &handle, "beach-reclined");
    hold(&mut app, KeyCode::KeyD, 10);
    let rotation = app.world().get::<Transform>(sunbed.id).unwrap().rotation;
    assert!((rotation * Vec3::Z).distance(sunbed.pose.rotation * Vec3::Z) < 1e-5);
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 40);
    let w = walk(&app);
    assert!(w.rest.is_none() && w.room.clear(w.position));
    assert!(w.position.distance(from) < 0.01);
    let world = app.world_mut();
    let (bottle, _, cola) = world
        .query::<(Entity, &Object, &GlobalTransform)>()
        .iter(world)
        .find(|(_, o, _)| o.0 == "beach-cola")
        .unwrap();
    let top = cola.translation();
    let support = world.get::<ChildOf>(bottle).unwrap().parent();
    assert_eq!(world.get::<Object>(support).unwrap().0, "beach-table");
    let table = world.get::<GlobalTransform>(support).unwrap().translation();
    let height = world.get::<Body>(support).unwrap().size[1];
    assert!((top.y - table.y - height).abs() < 0.003);
    assert!(world.get::<InheritedVisibility>(support).unwrap().get());
    let mut objects = world.query::<(&Object, &GlobalTransform)>();
    let [mattress, pine, red] = ["airbed", "skiff-pine", "skiff-red"].map(|key| {
        objects
            .iter(world)
            .find(|(o, _)| o.0 == key)
            .unwrap()
            .1
            .translation()
    });
    at(
        &mut app,
        center.xz() + Vec2::new(-1.48, 2.45),
        center + Vec3::Y * 0.37,
    );
    shot(&mut app, &handle, "beach-chair");
    at(
        &mut app,
        mattress.xz() + Vec2::new(-1.48, 2.45),
        mattress + Vec3::Y * 0.12,
    );
    shot(&mut app, &handle, "beach-mattress");
    let beside = table.xz() + Vec2::Y * 1.1;
    at(&mut app, beside, top + Vec3::Y * 0.15);
    shot(&mut app, &handle, "beach-table");
    let world = app.world_mut();
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyE);
    world.run_system_once(crate::handling::drag).unwrap();
    assert!(world.resource::<crate::handling::Hands>().busy());
    assert!(world.get::<ChildOf>(bottle).is_none());
    frames(&mut app, 4);
    let world = app.world_mut();
    assert!(
        world
            .get::<GlobalTransform>(bottle)
            .unwrap()
            .translation()
            .y
            > top.y + 0.03
    );
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyE);
    world.run_system_once(crate::handling::drag).unwrap();
    assert!(!world.resource::<crate::handling::Hands>().busy());
    frames(&mut app, 24);
    assert_eq!(
        app.world().get::<ChildOf>(bottle).unwrap().parent(),
        support
    );
    let boats = pine.lerp(red, 0.5);
    at(
        &mut app,
        boats.xz() + Vec2::new(2.4, 4.7),
        boats + Vec3::Y * 0.38,
    );
    shot(&mut app, &handle, "beach-boats");
    at(
        &mut app,
        red.xz() + Vec2::new(1.05, 2.25),
        red + Vec3::Y * 0.38,
    );
    shot(&mut app, &handle, "beach-oars");
    at(&mut app, Vec2::new(-0.84, -11.22), center + Vec3::Y * 0.35);
    shot(&mut app, &handle, "beach-day");
    app.world_mut().resource_mut::<Walk>().light = walk::Light::Dusk;
    frames(&mut app, 12);
    shot(&mut app, &handle, "beach-dusk");
    at(&mut app, Vec2::new(0., 2.), Vec3::new(0., 1., -5.));
    at(&mut app, beside, top + Vec3::Y * 0.15);
    let world = app.world();
    assert!(world.get::<InheritedVisibility>(support).unwrap().get());
    assert!(world.get::<InheritedVisibility>(bottle).unwrap().get());
    assert_eq!(world.get::<ChildOf>(bottle).unwrap().parent(), support);
    let returned = world.get::<GlobalTransform>(bottle).unwrap().translation();
    assert!(
        returned.distance(top) < 0.003,
        "bottle returned at {returned:?}"
    );
}

#[test]
#[ignore = "drive real furniture, monitor framing, both pavilion exits and demo shutdown"]
fn check_seating() {
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.world_mut().spawn(crate::preview::window());
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    let center = Vec3::new(-2.90, 0.66, 1.22);
    at(&mut app, Vec2::new(-1.32, 2.38), center);
    shot(&mut app, &handle, "workspace-13");
    let w = app.world_mut();
    let joints = w
        .query_filtered::<&Name, With<crate::lift::Joint>>()
        .iter(w)
        .map(ToString::to_string)
        .collect::<Vec<_>>();
    assert_eq!(joints.len(), 9, "{joints:?}");
    assert!(joints.iter().any(|s| s.starts_with("Level shoe")));
    assert!(joints.iter().any(|s| s.starts_with("Caster base")));
    let desk = walk(&app).room.desk.unwrap();
    let lamp = walk(&app).room.lamp;
    let w = app.world_mut();
    let id = w
        .query::<(Entity, &Object)>()
        .iter(w)
        .find(|(_, o)| o.0 == "notebook")
        .unwrap()
        .0;
    let book = w.get::<GlobalTransform>(id).unwrap().translation();
    at(&mut app, Vec2::new(-1.35, 1.74), center);
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 32);
    let start = walk(&app).position;
    assert!(walk(&app).rest.is_some() && walk(&app).zoom == 0.);
    hold(&mut app, KeyCode::KeyS, 12);
    frames(&mut app, 12);
    assert!(walk(&app).position.distance(start) > 0.25);
    press(&mut app, KeyCode::KeyF);
    frames(&mut app, 95);
    let w = walk(&app);
    assert!(
        w.rest.is_some() && w.zoom > 0.99,
        "dock failure at {:?}, zoom {}",
        w.position,
        w.zoom
    );
    let camera = w.camera();
    assert!(
        camera
            .forward()
            .dot((desk.monitor() - camera.translation).normalize())
            > 0.999
    );
    shot(&mut app, &handle, "monitor-13");
    check_screen(&mut app);
    track_lift(&mut app);
    app.world_mut()
        .resource_mut::<Walk>()
        .seated_input(Vec2::splat(35.), false);
    frames(&mut app, 3);
    assert!((walk(&app).pitch + 1.03).abs() < 0.02);
    hold(&mut app, KeyCode::KeyA, 23);
    let rotated = walk(&app)
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Office)
        .unwrap()
        .pose;
    assert!(angle(rotated.rotation.to_euler(EulerRot::YXZ).0 - PI).abs() > 0.65);
    assert_eq!(walk(&app).zoom, 0.);
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 54);
    assert!(walk(&app).rest.is_none() && walk(&app).room.clear(walk(&app).position));
    let parked = walk(&app)
        .room
        .seats
        .iter()
        .find(|s| s.kind == Kind::Office)
        .unwrap();
    assert_eq!(parked.pose.translation, rotated.translation);
    at(
        &mut app,
        Vec2::new(-1.39, 1.48),
        Vec3::new(-2.665, 0.91, 0.),
    );
    let low = walk(&app).room.desk.unwrap();
    let w = app.world_mut();
    let ball = w.query_filtered::<Entity, With<Ball>>().single(w).unwrap();
    let rider = low.pose.transform_point(Vec3::new(0.69, 0.926, -0.23));
    w.get_mut::<Transform>(ball).unwrap().translation = rider;
    panel_key(&mut app, KeyCode::Digit3);
    frames(&mut app, 248);
    frames(&mut app, 10);
    let w = walk(&app);
    let extension = w.room.desk.unwrap().extension();
    println!("lift {extension}, blocked {}", w.lift_blocked);
    assert!((extension - 0.394).abs() < 0.001);
    assert!((w.room.lamp.y - lamp.y - extension).abs() < 0.001);
    assert!(
        (app.world()
            .get::<GlobalTransform>(id)
            .unwrap()
            .translation()
            .y
            - book.y
            - extension)
            .abs()
            < 0.001
    );
    let after = app.world().get::<Transform>(ball).unwrap().translation;
    assert!(
        (after.y - rider.y - extension + low.extension()).abs() < 0.002,
        "ball {after:?}"
    );
    shot(&mut app, &handle, "standing-13");
    crate::lift::panel::check_clicks(app.world_mut());
    panel_key(&mut app, KeyCode::Numpad1);
    frames(&mut app, 248);
    frames(&mut app, 10);
    assert!((walk(&app).room.desk.unwrap().extension() + 0.206).abs() < 0.001);

    for s in walk(&app).room.seats.clone() {
        let center = s.pose.translation;
        let (from, name) = match s.kind {
            Kind::Office => continue,
            Kind::Sofa => (Vec2::new(0., 6.44), "sofa"),
            Kind::Sunbed => (center.xz() - Vec2::X * 1.15, "sunbed"),
            Kind::Lounge if center.z < 0. => (Vec2::new(3.12, 0.05), "lounge-a"),
            Kind::Lounge => (Vec2::new(3.15, -0.07), "lounge-b"),
            Kind::Fixed(_) => approach(s),
            Kind::Bench(side) => (
                aisle(0., 0.94),
                if side < 0 { "bench-l" } else { "bench-r" },
            ),
        };
        if s.is_sofa() {
            app.world_mut()
                .resource_mut::<crate::handling::Hands>()
                .enabled = true;
        }
        at(
            &mut app,
            from,
            center
                + Vec3::Y
                    * match s.kind {
                        Kind::Sofa => 0.91,
                        Kind::Sunbed => 0.36,
                        _ => 0.49,
                    },
        );
        press(&mut app, KeyCode::KeyE);
        frames(&mut app, 52);
        assert!(walk(&app).rest.is_some(), "{name}");
        shot(&mut app, &handle, name);
        hold(&mut app, KeyCode::KeyD, 20);
        press(&mut app, KeyCode::KeyE);
        frames(&mut app, 90);
        let w = walk(&app);
        println!("{name} exited at {:?}, heading {}", w.position, w.yaw);
        assert!(w.rest.is_none() && w.room.clear(w.position));
        if s.is_bench() {
            assert!(!garden::shelter(w.position));
            assert!(w.camera().forward().xz().dot(-w.position.normalize()) > 0.84);
        }
    }
    shot(&mut app, &handle, "trail-13");
    at(
        &mut app,
        Vec2::new(-1.865, 7.21),
        Vec3::new(-3.035, 0.67, 7.24),
    );
    assert!(matches!(walk(&app).action(), Some(Action::Bed)));
    press(&mut app, KeyCode::KeyE);
    let from = walk(&app).position;
    frames(&mut app, 35);
    press(&mut app, KeyCode::KeyR);
    frames(&mut app, 2);
    assert!(walk(&app).rest.is_none() && walk(&app).position == from);
    press(&mut app, KeyCode::KeyE);
    frames(&mut app, 72);
    assert!(walk(&app).camera().forward().y > 0.98 && app.should_exit().is_none());
    for _ in 0..15 {
        app.update();
        if let Some(result) = app.should_exit() {
            assert!(result.is_success());
            return;
        }
    }
    panic!("demo did not exit");
}
