use super::*;
use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};
use std::time::{Duration, Instant};

#[test]
fn numbered_body_starts_on_the_right_and_every_leaf_is_reachable() {
    for count in 1..36 {
        for prefix in 0..count {
            for (front, back) in [(false, false), (true, false), (true, true)] {
                let f = Folios::bounds(
                    count,
                    prefix,
                    crate::library::binding::Covers { front, back },
                );
                assert_eq!(f.inside(1), f.start);
                assert_eq!(f.inside(count), f.end);
                let mut visited = Vec::new();
                let mut n = f.start;
                while n <= f.end {
                    let [a, b] = f.pair(n);
                    if a > 0 {
                        assert_eq!(f.number(a) % 2, 0);
                        visited.push(a);
                    }
                    if b > 0 {
                        assert_eq!(f.number(b) % 2, 1);
                        visited.push(b);
                    }
                    let next = f.next(n);
                    assert!(next > n);
                    if next <= f.end {
                        assert_eq!(f.prev(next), n);
                    }
                    n = next;
                }
                assert_eq!(visited, (f.start..=f.end).collect::<Vec<_>>());
            }
        }
    }
}

#[test]
fn reading_is_kept_per_file_and_corrupt_state_is_preserved() {
    let path = std::env::temp_dir().join(format!("reading-{}.json", std::process::id()));
    let book = Path::new("One.pdf");
    let place = Place {
        page: 9,
        marks: BTreeSet::from([5, 9]),
    };
    store(&path, book, &place).unwrap();
    store(&path, Path::new("Two.fb2"), &Place::default()).unwrap();
    let entries = journal(&path).unwrap();
    assert_eq!(&entries[book], &place);
    assert_eq!(entries.len(), 2);
    fs::write(&path, "damaged").unwrap();
    assert!(store(&path, book, &place).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"damaged");
    fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn text_and_fictionbook_notes_cross_real_pages() {
    let path = std::env::temp_dir().join(format!("long-book-{}.fb2", std::process::id()));
    let text = "Из окна видна опушка леса. ".repeat(600);
    let fb = format!(
        r##"<FictionBook xmlns:l="x"><body><section><title><p>Глава 1</p></title>
        <p>Лес<a l:href="#note">[1]</a></p><p>{text}</p></section></body>
        <body name="notes"><section id="note"><p>Примечание</p></section></body></FictionBook>"##
    );
    fs::write(&path, fb).unwrap();
    let book = flow::Book::open(&path, "fb2").unwrap();
    assert_eq!(book.index.chapters, [("Глава 1".into(), 1)]);
    assert_eq!(book.index.links.len(), 1);
    let link = &book.index.links[0];
    assert_eq!(link.page, 1);
    assert_eq!(link.to, book.pages.len());
    assert!(link.to > 1 && link.rect.width() > 0.);
    assert!(
        book.raster(link.to, 1800)
            .unwrap()
            .pixels()
            .any(|p| p[0] < 100)
    );
    fs::write(&path, text).unwrap();
    assert!(flow::Book::open(&path, "txt").unwrap().pages.len() > 2);
    fs::remove_file(path).unwrap();
}

#[cfg(windows)]
#[test]
fn epub_spine_order_and_relative_notes() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("reader-{}.epub", std::process::id()));
    let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
    for (name, data) in [
        (
            "META-INF/container.xml",
            r#"<container><rootfile full-path="Book/main.opf"/></container>"#,
        ),
        (
            "Book/main.opf",
            r#"<package><manifest><item id="n" href="n.xhtml"/><item id="a" href="text/a.xhtml"/></manifest><spine><itemref idref="a"/><itemref idref="n"/></spine></package>"#,
        ),
        (
            "Book/text/a.xhtml",
            r#"<html><body><h1>Глава</h1><p><a href="../n.xhtml#id">1</a></p></body></html>"#,
        ),
        (
            "Book/n.xhtml",
            r#"<html><body><h2 id="id">Заметки</h2></body></html>"#,
        ),
    ] {
        zip.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    drop(zip.finish().unwrap());
    let book = flow::Book::open(&path, "epub").unwrap();
    assert_eq!(
        book.index.chapters,
        [("Глава".into(), 1), ("Заметки".into(), 1)]
    );
    assert_eq!(book.index.links.len(), 1);
    fs::remove_file(path).unwrap();
}

fn reader(app: &App) -> &Reader {
    app.world().resource::<Library>().reader.as_ref().unwrap()
}
fn key(app: &mut App, key: KeyCode) {
    let w = app.world_mut();
    w.resource_mut::<ButtonInput<KeyCode>>().press(key);
    w.run_system_once(super::update).unwrap();
    w.resource_mut::<ButtonInput<KeyCode>>().reset(key);
}
fn settle(app: &mut App) {
    let start = Instant::now();
    for _ in 0..1000 {
        app.update();
        let r = reader(app);
        assert!(r.error.is_none(), "{:?}", r.error);
        if r.shown != 0 && r.shown == r.wanted && r.turn.is_none() && r.index.is_some() {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "timeout");
    }
    panic!("reader did not settle");
}

#[cfg(windows)]
#[test]
#[ignore = "render an actual book and reopen a marked spread at 5120 x 2160"]
fn read_spread() {
    use crate::{handling::Hands, library::Book};
    let path = std::env::var_os("CHESNOV_TEST_PDF")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/North Woods.pdf")
        });
    let tmp = std::env::temp_dir().join(format!("chesnov-reader-{}", std::process::id()));
    fs::create_dir(&tmp).unwrap();
    let manifest = tmp.join("library.json");
    let mut lib = Library::load(manifest.clone());
    lib.add(path.clone()).unwrap();
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1. / 30.,
    )));
    app.insert_resource(lib);
    app.world_mut().spawn(Window {
        focused: true,
        resolution: (5120, 2160).into(),
        ..default()
    });
    let start = Instant::now();
    let id = loop {
        app.update();
        let w = app.world_mut();
        if let Some(id) = w.query_filtered::<Entity, With<Book>>().iter(w).next() {
            break id;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
    };
    let pivot = app
        .world()
        .get::<Children>(id)
        .unwrap()
        .iter()
        .find(|&child| {
            app.world()
                .get::<crate::library::binding::Cover>(child)
                .is_some()
        })
        .unwrap();
    let point = app
        .world()
        .get::<GlobalTransform>(id)
        .unwrap()
        .transform_point(Vec3::new(
            0.,
            crate::library::HEIGHT * 0.5,
            crate::library::WIDTH * 0.5,
        ));
    {
        let mut walk = app.world_mut().resource_mut::<crate::walk::Walk>();
        walk.position = Vec2::new(0.82, 2.67);
        let d = point - walk.camera().translation;
        walk.yaw = (-d.x).atan2(-d.z);
        walk.pitch = d.y.atan2(d.xz().length());
    }
    app.update();
    let rest = *app.world().get::<Transform>(pivot).unwrap();
    let support = *app.world().get::<Transform>(id).unwrap();
    let start_reading = |app: &mut App| {
        let w = app.world_mut();
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(crate::handling::drag).unwrap();
        assert_eq!(w.resource::<Hands>().book, Some(id));
        let mut keys = w.resource_mut::<ButtonInput<KeyCode>>();
        keys.clear_just_pressed(KeyCode::KeyE);
        keys.release(KeyCode::KeyE);
        w.run_system_once(crate::handling::drag).unwrap();
        assert_eq!(
            w.resource::<Hands>().fired,
            Some(crate::handling::Action::Read)
        );
        w.run_system_once(crate::library::update).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyE);
    };
    start_reading(&mut app);
    for _ in 0..7 {
        app.update();
    }
    assert!(reader(&app).lift() > 0. && reader(&app).lift() < 1.);
    assert_eq!(reader(&app).shown, 0);
    assert_ne!(*app.world().get::<Transform>(pivot).unwrap(), rest);
    assert_eq!(*app.world().get::<Transform>(id).unwrap(), support);
    key(&mut app, KeyCode::Escape);
    app.update();
    assert!(!app.world().resource::<Library>().reading());
    assert_eq!(*app.world().get::<Transform>(pivot).unwrap(), rest);
    let clock = Instant::now();
    start_reading(&mut app);
    settle(&mut app);
    assert_eq!(
        app.world().get::<Visibility>(pivot),
        Some(&Visibility::Hidden)
    );
    let r = reader(&app);
    let index = r.index.as_ref().unwrap();
    println!(
        "reader open {:?}, {} pages, {} chapters, {} links",
        clock.elapsed(),
        r.count,
        index.chapters.len(),
        index.links.len()
    );
    assert_eq!(r.shown, r.folios().start);
    assert_eq!(
        app.world().get::<Book>(id).unwrap().thickness,
        crate::library::thickness(r.count)
    );
    let printed = std::env::var("CHESNOV_TEST_PAGE")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(146)
        .clamp(1, r.folios().number(r.folios().end));
    let page = r.folios().inside(printed + index.prefix);
    let f = r.folios();
    println!("Inner leaves {}-{}, prefix {}", f.start, f.end, f.prefix);
    if let Ok(expected) = std::env::var("CHESNOV_TEST_BOUNDS") {
        assert_eq!(format!("{}-{}", f.start, f.end), expected);
        fs::create_dir_all("target/preview").unwrap();
        for (name, jump, outward, n) in [
            ("end", KeyCode::End, KeyCode::ArrowRight, f.end),
            ("start", KeyCode::Home, KeyCode::ArrowLeft, f.start),
        ] {
            key(&mut app, jump);
            settle(&mut app);
            key(&mut app, outward);
            settle(&mut app);
            let r = reader(&app);
            assert_eq!(r.shown, n);
            assert!(r.cache.keys().all(|p| (f.start..=f.end).contains(p)));
            crate::preview::snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8()
                .save(format!("target/preview/reader-{name}.png"))
                .unwrap();
        }
    }
    for c in printed.to_string().bytes() {
        let digits = [
            KeyCode::Digit0,
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::Digit5,
            KeyCode::Digit6,
            KeyCode::Digit7,
            KeyCode::Digit8,
            KeyCode::Digit9,
        ];
        key(&mut app, digits[(c - b'0') as usize]);
    }
    key(&mut app, KeyCode::Enter);
    settle(&mut app);
    assert_eq!(reader(&app).shown, page);
    key(&mut app, KeyCode::KeyB);
    assert!(reader(&app).place.marks.contains(&page));
    key(&mut app, KeyCode::Escape);
    assert!(!app.world().resource::<Library>().reading());
    let tab = |app: &mut App| {
        let w = app.world_mut();
        *w.query_filtered::<&Visibility, With<crate::library::binding::Tab>>()
            .single(w)
            .unwrap()
    };
    assert_eq!(tab(&mut app), Visibility::Inherited);
    app.update();
    assert_eq!(
        app.world().get::<Visibility>(pivot),
        Some(&Visibility::Inherited)
    );
    start_reading(&mut app);
    if std::env::var_os("CHESNOV_LIFT_FRAMES").is_some() {
        fs::create_dir_all("target/preview").unwrap();
        for (frame, steps) in [("rise", 9), ("raised", 3), ("match", 4), ("swing", 6)].into_iter() {
            for _ in 0..steps {
                app.update();
            }
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
            let image = crate::preview::snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            image
                .save(format!("target/preview/reader-{frame}.png"))
                .unwrap();
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
                1. / 30.,
            )));
        }
    }
    settle(&mut app);
    assert_eq!(reader(&app).shown, page);
    assert!(reader(&app).place.marks.contains(&page));
    let frame = crate::preview::snapshot(&mut app, &handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8();
    assert_eq!(frame.dimensions(), (5120, 2160));
    fs::create_dir_all("target/preview").unwrap();
    frame.save("target/preview/reader-open.png").unwrap();
    if std::env::var_os("CHESNOV_READER_RESIZE").is_some() {
        for (width, height) in [(1280, 800), (2560, 1378), (5120, 2160)] {
            let w = app.world_mut();
            w.resource_mut::<Assets<Image>>()
                .get_mut(&handle)
                .unwrap()
                .resize(bevy::render::render_resource::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                });
            let until = Instant::now() + Duration::from_secs(30);
            loop {
                app.update();
                let r = reader(&app);
                assert_eq!(r.shown, page);
                assert!(r.error.is_none());
                let f = r.folios();
                if (f.first(page)..=f.last(page))
                    .all(|n| r.cache[&n].viewport == UVec2::new(width, height))
                {
                    break;
                }
                assert!(
                    Instant::now() < until,
                    "page raster did not match resized viewport"
                );
            }
            let image = crate::preview::snapshot(&mut app, &handle)
                .try_into_dynamic()
                .unwrap();
            assert_eq!(image.width(), width);
            assert_eq!(image.height(), height);
            image
                .save(format!("target/preview/reader-{width}.png"))
                .unwrap();
        }
    }
    if printed == 146 {
        key(&mut app, KeyCode::ArrowLeft);
        settle(&mut app);
        assert_eq!(reader(&app).shown, page - 2);
        key(&mut app, KeyCode::ArrowRight);
        settle(&mut app);
        assert_eq!(reader(&app).shown, page);
    }
    if let Some((_, dest)) = reader(&app)
        .index
        .as_ref()
        .unwrap()
        .chapters
        .last()
        .cloned()
        && dest != page
    {
        key(&mut app, KeyCode::KeyC);
        let mut lib = app.world_mut().resource_mut::<Library>();
        let r = lib.reader.as_mut().unwrap();
        r.act(Action::Jump(dest));
        settle(&mut app);
        assert_eq!(reader(&app).shown, dest);
        key(&mut app, KeyCode::Backspace);
        settle(&mut app);
        assert_eq!(reader(&app).shown, page);
    }
    key(&mut app, KeyCode::KeyB);
    assert!(reader(&app).place.marks.is_empty());
    key(&mut app, KeyCode::Escape);
    assert_eq!(tab(&mut app), Visibility::Hidden);
    if std::env::var_os("CHESNOV_TEST_BOUNDS").is_some() {
        // Recreate a position and a bookmark on a cover in the old full-file mode.
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ControlLeft);
        start_reading(&mut app);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::ControlLeft);
        settle(&mut app);
        let full = reader(&app);
        assert_eq!((full.folios().start, full.folios().end), (1, full.count));
        let (jump, expected) = if f.end < full.count {
            (KeyCode::End, f.end)
        } else {
            (KeyCode::Home, f.start)
        };
        key(&mut app, jump);
        settle(&mut app);
        key(&mut app, KeyCode::KeyB);
        key(&mut app, KeyCode::Escape);
        app.update();
        start_reading(&mut app);
        settle(&mut app);
        assert_eq!(reader(&app).shown, expected);
        assert_eq!(reader(&app).place.marks, BTreeSet::from([expected]));
        key(&mut app, KeyCode::Escape);
    }
    fs::remove_file(manifest).unwrap();
    fs::remove_file(tmp.join("reading.json")).unwrap();
    fs::remove_dir(tmp).unwrap();
}
