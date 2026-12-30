use super::*;
use bevy::{
    ecs::system::RunSystemOnce,
    input::{ButtonState, mouse::MouseButtonInput},
    time::TimeUpdateStrategy,
};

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
    assert_eq!(reopened.files, std::slice::from_ref(&file));
    let other = dir.join("Вторая.pdf");
    fs::write(&other, b"pdf").unwrap();
    assert_eq!(reopened.add(other.clone()), Ok(1));
    assert_eq!(
        Library::load(path.clone()).files,
        [file.clone(), other.clone()]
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
fn every_spine_fits_the_board() {
    let mut world = World::new();
    let shelf = world.spawn_empty().id();
    let mut previous = None;
    for i in 0..CAPACITY {
        let entity = world.spawn(Book::home(i, shelf));
        let pose = *entity.get::<Transform>().unwrap();
        let body = *entity.get::<Body>().unwrap();
        assert_eq!(pose.translation.y, BOARD.size[1]);
        assert!(pose.translation.z.abs() + body.half().x <= BOARD.half().z);
        assert!(pose.translation.x.abs() + body.half().z <= BOARD.half().x);
        if let Some(last) = previous {
            assert!(!body.overlaps(pose, body, last));
        }
        previous = Some(pose);
    }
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
    let (Some(Picture(front)), Some(Picture(back))) = pages::load(&specimen()).unwrap() else {
        panic!("no PDF images");
    };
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
        let (Some(Picture(front)), Some(Text(last))) = pages::load(p).unwrap() else {
            panic!("missing cover or passage");
        };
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

#[test]
#[ignore = "render the shelf, carry a real body to a desk and return it at 5120 x 2160"]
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
    let from = Vec2::new(-3.08, 2.50);
    let point = Vec3::new(-4.14, 2.19, 3.37);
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
    w.resource_mut::<Library>().files = [
        "Путь к озеру.epub",
        "Высокие сосны.pdf",
        "Остров сокровищ.fb2",
        "Лес и горы.epub",
        "Белые ночи.pdf",
    ]
    .map(PathBuf::from)
    .to_vec();
    w.resource_mut::<Library>().files[2] = specimen();
    w.get_mut::<Window>(win)
        .unwrap()
        .set_cursor_position(Some(Vec2::new(2560., 1080.)));
    for _ in 0..15 {
        app.update();
    }
    shot(&mut app, &handle, "shelf");
    let w = app.world_mut();
    let (id, _, home) = w
        .query::<(Entity, &Book, &GlobalTransform)>()
        .iter(w)
        .find(|(_, b, _)| b.slot == 2)
        .unwrap();
    let home = home.translation();
    assert_eq!(w.resource::<Hands>().book, Some(id));
    mouse(&mut app, win, ButtonState::Pressed);
    assert!(app.world().resource::<Hands>().busy());
    assert!(!app.world().get::<Book>(id).unwrap().shelved);
    assert_eq!(
        app.world().get::<Body>(id).unwrap().size,
        [WIDTH, THICK, HEIGHT]
    );
    let desk = Vec3::new(-1.87, 0.806, 0.32);
    aim(&mut app, Vec2::new(-1.87, 1.08), desk);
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
    aim(&mut app, Vec2::new(-1.87, 0.51), desk + Vec3::Y * 0.04);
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
}
