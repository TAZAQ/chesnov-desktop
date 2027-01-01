use super::*;
use bevy::{
    ecs::system::RunSystemOnce,
    input::{ButtonState, mouse::MouseButtonInput},
    time::TimeUpdateStrategy,
};

#[test]
fn keep_text_pages_when_only_the_front_is_illustrated() {
    use binding::Covers;
    use pages::Page::Picture;
    let art = image::RgbImage::from_pixel(300, 400, image::Rgb([153, 29, 60]));
    let mut last = image::RgbImage::from_pixel(300, 400, image::Rgb([255; 3]));
    for x in (10..290).step_by(4) {
        last.put_pixel(x, 360, image::Rgb([0; 3]));
    }
    let pages = (Some(Picture(art.clone())), Some(Picture(last.clone())));
    assert_eq!(Covers::detect(&pages, 3), Covers::default());
    assert_eq!(
        Covers::detect(&pages, 80),
        Covers {
            front: true,
            back: false
        }
    );
    for x in (20..104).step_by(3) {
        for y in 340..375 {
            last.put_pixel(x, y, image::Rgb([0; 3]));
        }
    }
    assert_eq!(
        Covers::detect(&(Some(Picture(art)), Some(Picture(last))), 80),
        Covers {
            front: true,
            back: true
        }
    );
}

#[test]
fn imports_reopen_and_never_overwrite_an_unreadable_index() {
    let dir = std::env::temp_dir().join(format!("chesnov-books-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("library.json");
    let file = dir.join("Чёрная сосна.EpUb");
    assert_eq!(details(&file), Some(("Чёрная сосна", "epub")));
    for ext in ["pdf", "FB2", "epub", "djvu", "TXT", "RtF", "azw3", "mobi"] {
        assert!(details(&file.with_extension(ext)).is_some());
    }
    let mut lib = Library::load(path.clone());
    assert!(lib.add(file.clone()).is_err());
    fs::write(&file, b"local file").unwrap();
    assert!(lib.add(PathBuf::from("Cargo.toml")).is_err());
    assert_eq!(lib.add(file.clone()), Ok(0));
    assert!(lib.add(file.clone()).is_err());
    let mut reopened = Library::load(path.clone());
    assert_eq!(reopened.files, [Some(file.clone())]);
    let other = dir.join("Вторая.pdf");
    fs::write(&other, b"pdf").unwrap();
    assert_eq!(reopened.add(other.clone()), Ok(1));
    assert_eq!(
        Library::load(path.clone()).files,
        [Some(file.clone()), Some(other.clone())]
    );
    fs::write(&path, b"broken").unwrap();
    assert!(Library::load(path.clone()).add(file.clone()).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    assert_eq!(fs::read(&file).unwrap(), b"local file");
    for p in [file, other, path] {
        fs::remove_file(p).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn removal_is_durable_and_an_empty_slot_can_be_reused() {
    let index = std::env::temp_dir().join(format!("chesnov-remove-{}.json", std::process::id()));
    let file = specimen();
    let original = fs::read(&file).unwrap();
    // Start with a full v0.14.1 array of paths, including missing files.
    let mut list = (0..CAPACITY)
        .map(|i| PathBuf::from(format!("missing-{i}.pdf")))
        .collect::<Vec<_>>();
    list[1] = file.clone();
    fs::write(&index, serde_json::to_vec(&list).unwrap()).unwrap();
    let mut lib = Library::load(index.clone());
    let blocked = index.with_extension("json.tmp");
    fs::create_dir(&blocked).unwrap();
    assert!(lib.remove(1).is_err());
    assert_eq!(lib.file(1), Some(file.as_path()));
    assert_eq!(lib.files, Library::load(index.clone()).files);
    fs::remove_dir(blocked).unwrap();
    lib.remove(1).unwrap();
    assert!(lib.remove(1).is_err());
    assert_eq!(fs::read(&file).unwrap(), original);
    let mut reopened = Library::load(index.clone());
    assert_eq!(reopened.file(1), None);
    assert_eq!(reopened.file(2), Some(list[2].as_path()));
    assert_eq!(reopened.add(file), Ok(1));
    for slot in 0..CAPACITY {
        reopened.remove(slot).unwrap();
    }
    assert!(Library::load(index.clone()).files.is_empty());
    assert_eq!(fs::read_to_string(&index).unwrap(), "[]");
    fs::remove_file(index).unwrap();
}

#[test]
fn white_covers_with_dark_art_keep_a_white_spine() {
    use image::{Rgb, RgbImage};
    let paper = [252, 251, 249];
    let art = [60, 16, 24];
    let color = |ink_rows| {
        binding::cloth(&pages::Page::Picture(RgbImage::from_fn(
            100,
            100,
            |_, y| Rgb(if y < ink_rows { art } else { paper }),
        )))
    };
    assert_eq!(color(32), paper);
    assert_eq!(color(95), art);
    let (text, _) = binding::inks(paper);
    assert!(text.iter().all(|&v| v < 70));
}

#[test]
fn unreadable_pdfs_get_a_white_fallback_in_any_slot() {
    for slot in [0, CAPACITY - 1] {
        let atlas = binding::jacket(slot, "Missing", "pdf", (None, None));
        let cloth = 960 * 4;
        assert_eq!(&atlas.data.unwrap()[cloth..cloth + 3], &[252; 3]);
    }
}

#[test]
fn every_spine_fits_the_cabinet_and_leaves_room_for_the_vases() {
    let cabinet = Body::fixed([2.56, 0.715, 0.64]);
    let mut world = World::new();
    let shelf = world.spawn((Shelf, cabinet)).id();
    let ids = (0..CAPACITY)
        .map(|i| world.spawn(Book::home(i, thickness(2000), shelf)).id())
        .collect::<Vec<_>>();
    world.run_system_once(arrange).unwrap();
    let mut previous = None;
    for id in ids {
        let entity = world.entity(id);
        let pose = *entity.get::<Transform>().unwrap();
        let body = *entity.get::<Body>().unwrap();
        assert_eq!(pose.translation.y, cabinet.size[1]);
        assert!(pose.translation.z.abs() + body.half().z <= cabinet.half().z);
        assert!(pose.translation.x.abs() + body.half().x <= cabinet.half().x);
        assert!(pose.translation.x + body.half().x < 0.26 - 0.0904 / 2.);
        if let Some(last) = previous {
            assert!(!body.overlaps(pose, body, last));
        }
        previous = Some(pose);
    }
}

#[test]
fn thin_and_thick_volumes_share_a_row_and_keep_their_own_space() {
    assert!(thickness(2) >= 0.008 && thickness(2) < thickness(150));
    assert!(thickness(150) < thickness(322) && thickness(322) < thickness(640));
    assert_eq!(thickness(321), thickness(322));
    let mut world = World::new();
    let shelf = world.spawn((Shelf, Body::fixed([2.56, 0.715, 0.64]))).id();
    let last = world.spawn(Book::home(4, thickness(640), shelf)).id();
    let first = world.spawn(Book::home(1, thickness(150), shelf)).id();
    world.run_system_once(arrange).unwrap();
    let x = |w: &World, id| w.get::<Transform>(id).unwrap().translation.x;
    let home = x(&world, last);
    assert!((home - x(&world, first) - (thickness(150) + thickness(640)) * 0.5 - GAP).abs() < 1e-6);
    let mut book = world.get_mut::<Book>(first).unwrap();
    book.shelved = false;
    assert_eq!(book.body().size, [WIDTH, thickness(150), HEIGHT]);
    world.run_system_once(arrange).unwrap();
    assert_eq!(x(&world, last), home);
    world.despawn(first);
    world.run_system_once(arrange).unwrap();
    assert!((home - x(&world, last) - thickness(150) - GAP).abs() < 1e-6);
}

#[test]
fn shelf_anchor_clips_smoothly_at_the_viewport_edge() {
    let middle = Vec4::new(0., 0., 0.5, 1.);
    let outside = Vec4::new(2., 0., 0.5, 1.);
    assert_eq!(
        visible_edge(middle, outside),
        Some([Vec2::splat(0.5), Vec2::new(1., 0.5)])
    );
    assert_eq!(visible_edge(outside, outside), None);
    assert_eq!(visible_edge(-middle, -middle), None);
}

fn specimen() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("data")
        .join("North Woods.pdf")
}

#[cfg(windows)]
#[test]
fn pdf_prints_both_ends_and_tints_the_spine() {
    use pages::Page::Picture;
    let ((Some(Picture(front)), Some(Picture(back))), count) = pages::load(&specimen()).unwrap()
    else {
        panic!("no PDF images");
    };
    assert_eq!(count, 3);
    let [r, g, b] = front.get_pixel(55, 55).0;
    assert!(g > r && b > r);
    let [r, g, b] = back.get_pixel(55, 55).0;
    assert!(r > g && r > b);
    let [r, g, b] = binding::cloth(&Picture(front));
    assert!(g > r && b > r);
}

#[test]
fn ebook_uses_the_embedded_cover_and_last_section() {
    use base64::prelude::*;
    use pages::Page::{Picture, Text};
    use std::io::{Cursor, Write};
    let mut png = Cursor::new(Vec::new());
    image::RgbImage::from_pixel(2, 2, image::Rgb([41, 39, 155]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let bytes = png.into_inner();
    let path = std::env::temp_dir().join(format!("chesnov-book-{}.epub", std::process::id()));
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (name,data) in [
        ("META-INF/container.xml",br#"<container><rootfile full-path="Book/main.opf"/></container>"#.as_slice()),
        ("Book/main.opf",br#"<package><manifest><item id="c" properties="cover-image" href="img/blue.png"/><item id="z" href="pages/end.xhtml"/></manifest><spine><itemref idref="z"/></spine></package>"#),
        ("Book/img/blue.png",bytes.as_slice()),
        ("Book/pages/end.xhtml",b"<html><body><p>The end</p><script>hidden</script></body></html>"),
    ] {
        zip.start_file(name,zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    drop(zip.finish().unwrap());
    let check = |p: &Path| {
        let ((Some(Picture(front)), Some(Text(last))), _count) = pages::load(p).unwrap() else {
            panic!("missing cover or passage");
        };
        #[cfg(windows)]
        assert_eq!(_count, 1);
        assert_eq!(front.get_pixel(0, 0).0, [41, 39, 155]);
        assert_eq!(last, "The end");
        fs::remove_file(p).unwrap();
    };
    check(&path);
    let path = path.with_extension("fb2");
    let source = format!(
        r##"<FictionBook xmlns:x="http://www.w3.org/1999/xlink"><coverpage><image x:href="#c"/></coverpage><body><p>The end</p></body><binary id="c">{}</binary></FictionBook>"##,
        BASE64_STANDARD.encode(bytes)
    );
    fs::write(&path, source).unwrap();
    check(&path);
}

fn aim(app: &mut App, at: Vec2, point: Vec3) {
    let mut w = app.world_mut().resource_mut::<Walk>();
    w.position = at;
    let d = point - w.camera().translation;
    w.yaw = (-d.x).atan2(-d.z);
    w.pitch = d.y.atan2(d.xz().length());
}

fn mouse(app: &mut App, window: Entity, state: ButtonState) {
    app.world_mut().write_message(MouseButtonInput {
        window,
        button: MouseButton::Left,
        state,
    });
    app.update();
}

fn shot(app: &mut App, handle: &Handle<Image>, name: &str) {
    for _ in 0..6 {
        app.update();
    }
    let image = crate::preview::snapshot(app, handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8();
    assert_eq!(image.dimensions(), (5120, 2160));
    image
        .save(format!("target/preview/library-{name}.png"))
        .unwrap();
}

fn wait_for_slot(app: &mut App, slot: usize) {
    let start = std::time::Instant::now();
    loop {
        app.update();
        let w = app.world_mut();
        if w.query::<&Book>().iter(w).any(|b| b.slot == slot) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "book {slot} did not appear"
        );
    }
}

#[test]
#[ignore = "render the cabinet, carry a real body to a desk and return it at 5120 x 2160"]
fn borrow_and_return() {
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    let win = app
        .world_mut()
        .spawn(Window {
            focused: true,
            resolution: (5120, 2160).into(),
            ..default()
        })
        .id();
    let from = Vec2::new(0.82, 2.67);
    let point = Vec3::new(1.06, 0.84, 4.095);
    aim(&mut app, from, point);
    shot(&mut app, &handle, "empty");
    let w = app.world_mut();
    assert!(w.query::<&Book>().iter(w).next().is_none());
    assert_eq!(
        *w.query_filtered::<&Visibility, With<Panel>>()
            .single(w)
            .unwrap(),
        Visibility::Inherited
    );
    w.resource_mut::<Library>().files = vec![
        Some("Путь к озеру.epub".into()),
        Some("Высокие сосны.pdf".into()),
        None,
        Some("Лес и горы.epub".into()),
        Some("Белые ночи.pdf".into()),
    ];
    // Deliver a real file after the initial scene has been rendered.
    let index = std::env::temp_dir().join(format!("chesnov-import-{}.json", std::process::id()));
    w.resource_mut::<Library>().manifest = Some(index.clone());
    w.resource_mut::<Library>().picker = Some(std::thread::spawn(|| Ok(Some(specimen()))));
    w.get_mut::<Window>(win)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(2560., 1080.)));
    wait_for_slot(&mut app, 2);
    assert_eq!(
        Library::load(index.clone()).file(2),
        Some(specimen().as_path())
    );
    fs::remove_file(index).unwrap();
    // Check the first frame of the book, before any subsequent asset updates.
    let w = app.world_mut();
    let children = w
        .query::<(&Book, &Children)>()
        .iter(w)
        .find(|(b, _)| b.slot == 2)
        .unwrap()
        .1;
    let parts = w.get::<Children>(children[0]).unwrap();
    let material = |i: usize| {
        let handle = w.get::<MeshMaterial3d<StandardMaterial>>(parts[i]).unwrap();
        w.resource::<Assets<StandardMaterial>>()
            .get(&handle.0)
            .unwrap()
    };
    assert_eq!(material(0).base_color, Color::srgb_u8(246, 246, 246));
    let image = w
        .resource::<Assets<Image>>()
        .get(material(1).base_color_texture.as_ref().unwrap())
        .unwrap();
    let pixel = |x: usize| {
        let offset = (1024 * 42 + x) * 4;
        let data = image.data.as_ref().unwrap();
        [data[offset], data[offset + 1], data[offset + 2]]
    };
    let [r, g, b] = pixel(150);
    assert!(g > r && b > r);
    let [r, g, b] = pixel(550);
    assert!(r > g && r > b);
    let (id, book, home) = w
        .query::<(Entity, &Book, &GlobalTransform)>()
        .iter(w)
        .find(|(_, b, _)| b.slot == 2)
        .unwrap();
    let point = home.transform_point(Vec3::new(0., HEIGHT * 0.5, WIDTH * 0.5));
    let thick = book.thickness;
    let home = home.translation();
    aim(&mut app, from, point);
    shot(&mut app, &handle, "shelf");
    assert_eq!(app.world().resource::<Hands>().book, Some(id));
    mouse(&mut app, win, ButtonState::Pressed);
    assert!(app.world().resource::<Hands>().busy());
    assert!(!app.world().get::<Book>(id).unwrap().shelved);
    assert_eq!(
        app.world().get::<Body>(id).unwrap().size,
        [WIDTH, thick, HEIGHT]
    );
    let desk = Vec3::new(-1.715, 0.806, 0.32);
    aim(&mut app, Vec2::new(-1.715, 1.08), desk);
    for _ in 0..12 {
        app.update();
    }
    mouse(&mut app, win, ButtonState::Released);
    for _ in 0..20 {
        app.update();
    }
    shot(&mut app, &handle, "desk");
    let w = app.world_mut();
    let p = w.get::<GlobalTransform>(id).unwrap().translation();
    assert!((p - desk).length() < 0.025, "{p:?}");
    assert!(
        w.get::<GlobalTransform>(id)
            .unwrap()
            .rotation()
            .angle_between(Quat::IDENTITY)
            < 0.001
    );
    assert_eq!(
        w.get::<ChildOf>(id).unwrap().parent(),
        w.resource::<Walk>().room.desk.unwrap().id
    );
    assert_eq!(w.resource::<Hands>().book, Some(id));
    assert_eq!(
        *w.query_filtered::<&Visibility, With<Panel>>()
            .single(w)
            .unwrap(),
        Visibility::Hidden
    );
    w.resource_mut::<Walk>().eye = 1.13;
    aim(&mut app, Vec2::new(-1.715, 0.51), desk + Vec3::Y * 0.04);
    shot(&mut app, &handle, "front");
    mouse(&mut app, win, ButtonState::Pressed);
    let w = app.world_mut();
    assert!(w.resource::<Hands>().busy());
    w.resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyV);
    w.run_system_once(update).unwrap();
    w.resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyV);
    assert!(w.get::<Book>(id).unwrap().back);
    for _ in 0..11 {
        app.update();
    }
    mouse(&mut app, win, ButtonState::Released);
    shot(&mut app, &handle, "back");
    let w = app.world_mut();
    w.resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::KeyH);
    w.run_system_once(update).unwrap();
    w.resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::KeyH);
    app.update();
    let w = app.world_mut();
    assert!(w.get::<Book>(id).unwrap().shelved);
    assert!(w.get::<Motion>(id).is_none());
    assert!(!w.get::<Book>(id).unwrap().back);
    w.resource_mut::<Walk>().eye = crate::walk::EYE;
    w.resource_mut::<Walk>().light = crate::walk::Light::Dusk;
    assert_eq!(w.get::<GlobalTransform>(id).unwrap().translation(), home);
    assert_eq!(w.query::<&Book>().iter(w).count(), 5);

    // Recall a dropped book with the actual on-screen button. The button
    // must not also initiate a drag on the object behind it.
    aim(&mut app, from, point);
    for _ in 0..4 {
        app.update();
    }
    mouse(&mut app, win, ButtonState::Pressed);
    mouse(&mut app, win, ButtonState::Released);
    for _ in 0..5 {
        app.update();
    }
    shot(&mut app, &handle, "dusk");
    let w = app.world_mut();
    assert!(!w.get::<Book>(id).unwrap().shelved);
    let center = w
        .query::<(&Action, &UiGlobalTransform)>()
        .iter(w)
        .find(|(a, _)| matches!(a, Action::Return))
        .unwrap()
        .1
        .translation;
    w.get_mut::<Window>(win)
        .unwrap()
        .set_cursor_position(Some(center));
    mouse(&mut app, win, ButtonState::Pressed);
    let w = app.world_mut();
    assert!(w.get::<Book>(id).unwrap().shelved);
    assert!(!w.resource::<Hands>().busy());
    assert_eq!(w.get::<GlobalTransform>(id).unwrap().translation(), home);
    // Cancelling must not quit the app. A click on a confirmation button
    // must apply to the original book, even after moving the cursor away.
    let index = std::env::temp_dir().join(format!("chesnov-confirm-{}.json", std::process::id()));
    w.resource_mut::<Library>().manifest = Some(index.clone());
    w.get_mut::<Window>(win)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(2560., 1080.)));
    mouse(&mut app, win, ButtonState::Released);
    let key = |app: &mut App, key: KeyCode| {
        let w = app.world_mut();
        w.resource_mut::<ButtonInput<KeyCode>>().press(key);
        if key == KeyCode::Escape {
            w.run_system_once(crate::input).unwrap();
        }
        w.run_system_once(update).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>().reset(key);
    };
    key(&mut app, KeyCode::Delete);
    assert!(app.world().resource::<Library>().confirming());
    key(&mut app, KeyCode::Escape);
    assert!(!app.world().resource::<Library>().confirming());
    assert!(app.should_exit().is_none());
    assert!(app.world().get::<Book>(id).is_some());
    assert!(!index.exists());
    app.world_mut().write_message(MouseButtonInput {
        window: win,
        button: MouseButton::Middle,
        state: ButtonState::Pressed,
    });
    shot(&mut app, &handle, "confirm");
    let w = app.world_mut();
    let at = w
        .query::<(&Action, &UiGlobalTransform)>()
        .iter(w)
        .find(|(a, _)| matches!(a, Action::Remove))
        .unwrap()
        .1
        .translation;
    w.get_mut::<Window>(win)
        .unwrap()
        .set_cursor_position(Some(at));
    mouse(&mut app, win, ButtonState::Pressed);
    mouse(&mut app, win, ButtonState::Released);
    let w = app.world_mut();
    assert!(w.get::<Book>(id).is_none());
    assert_eq!(w.query::<&Book>().iter(w).count(), 4);
    assert!(Library::load(index.clone()).file(2).is_none());
    assert_eq!(w.resource_mut::<Library>().add(specimen()), Ok(2));
    wait_for_slot(&mut app, 2);
    let w = app.world_mut();
    let replacement = w
        .query::<(Entity, &Book, &GlobalTransform)>()
        .iter(w)
        .find(|(_, b, _)| b.slot == 2)
        .unwrap();
    assert_ne!(replacement.0, id);
    assert_eq!(replacement.2.translation(), home);
    w.get_mut::<Window>(win)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(2560., 1080.)));
    mouse(&mut app, win, ButtonState::Pressed);
    assert!(app.world().resource::<Hands>().busy());
    key(&mut app, KeyCode::Delete);
    key(&mut app, KeyCode::Enter);
    mouse(&mut app, win, ButtonState::Released);
    let w = app.world_mut();
    assert!(!w.resource::<Hands>().busy());
    assert_eq!(w.query::<&Book>().iter(w).count(), 4);
    assert!(specimen().is_file());
    // Both the return target and the row must move with the cabinet.
    let (cabinet, transform) = w
        .query_filtered::<(Entity, &mut Transform), With<Shelf>>()
        .single_mut(w)
        .unwrap();
    // Move and rotate the cabinet gradually before testing a sudden change.
    let mut moved = *transform;
    moved.translation.z -= 0.18;
    moved.rotate_y(0.08);
    let (other, _, local) = w
        .query::<(Entity, &Book, &Transform)>()
        .iter(w)
        .find(|(_, b, _)| b.slot == 0)
        .unwrap();
    let local = *local;
    for _ in 0..40 {
        let mut pose = app.world_mut().get_mut::<Transform>(cabinet).unwrap();
        pose.translation.z -= 0.18 / 40.;
        pose.rotate_y(0.08 / 40.);
        app.update();
    }
    let w = app.world_mut();
    assert_eq!(w.get::<ChildOf>(other).unwrap().parent(), cabinet);
    let expected = moved.transform_point(local.translation);
    assert!(
        w.get::<GlobalTransform>(other)
            .unwrap()
            .translation()
            .distance(expected)
            < 0.001
    );
    aim(&mut app, from, expected + Vec3::Y * 0.1);
    for _ in 0..4 {
        app.update();
    }
    mouse(&mut app, win, ButtonState::Pressed);
    assert!(app.world().resource::<Hands>().busy());
    key(&mut app, KeyCode::KeyH);
    mouse(&mut app, win, ButtonState::Released);
    let w = app.world_mut();
    assert!(w.get::<Book>(other).unwrap().shelved);
    assert!(
        w.get::<GlobalTransform>(other)
            .unwrap()
            .translation()
            .distance(expected)
            < 0.001
    );
    // Even an abrupt movement keeps the book upright in its slot.
    w.get_mut::<Transform>(cabinet).unwrap().translation.z -= 0.1;
    app.update();
    let w = app.world_mut();
    assert!(w.get::<Book>(other).unwrap().shelved);
    assert_eq!(w.get::<ChildOf>(other).unwrap().parent(), cabinet);
    assert!(
        w.get::<GlobalTransform>(other)
            .unwrap()
            .translation()
            .distance(expected - Vec3::Z * 0.1)
            < 0.001
    );
    fs::remove_file(index).unwrap();
}

#[test]
#[ignore = "read a local test book in the bay and return to the lounge"]
fn check_reading_chair() {
    use crate::preview::tap;
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.world_mut().spawn(Window {
        focused: true,
        resolution: (5120, 2160).into(),
        ..default()
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    let dir = PathBuf::from("target/preview/reading-chair");
    fs::create_dir_all(&dir).unwrap();
    {
        let mut lib = app.world_mut().resource_mut::<Library>();
        lib.manifest = Some(dir.join("library.json"));
        lib.files = vec![Some("Озеро.epub".into()), None, Some(specimen())];
    }
    wait_for_slot(&mut app, 0);
    wait_for_slot(&mut app, 2);
    aim(
        &mut app,
        Vec2::new(3.47, 6.99),
        Vec3::new(4.785, 0.49, 6.71),
    );
    tap(&mut app, KeyCode::KeyE);
    for _ in 0..52 {
        app.update();
    }
    assert!(app.world().resource::<Walk>().in_reading_chair());
    tap(&mut app, KeyCode::Tab);
    assert_eq!(app.world().resource::<Library>().reading_slot, 2);
    shot(&mut app, &handle, "chair");
    tap(&mut app, KeyCode::Enter);
    for _ in 0..34 {
        app.update();
    }
    assert!(app.world().resource::<Library>().reading());
    shot(&mut app, &handle, "bay-reader");
    tap(&mut app, KeyCode::Escape);
    assert!(!app.world().resource::<Library>().reading());
    assert!(app.world().resource::<Walk>().in_reading_chair());
    tap(&mut app, KeyCode::KeyE);
    for _ in 0..45 {
        app.update();
    }
    let w = app.world().resource::<Walk>();
    assert!(w.rest.is_none() && w.room.clear(w.position));
}
