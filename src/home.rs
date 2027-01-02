//! Door motion stays on the same entities as the collider and the mesh.
//! A blocked panel can always be reversed by a second key press.
use crate::{
    garden,
    handling::{Action, Hands, ball},
    library::Library,
    walk::{RADIUS, WINDOWS, Walk},
    world::{Body, Object},
};
use bevy::prelude::*;

#[derive(Clone, Copy, Default)]
struct Travel {
    t: f32,
    closing: bool,
}
impl Travel {
    fn step(self, dt: f32) -> f32 {
        (self.t + dt * if self.closing { 1.26 } else { -1.26 }).clamp(0., 1.)
    }
    fn label(self) -> &'static str {
        if self.closing {
            "E   Открыть"
        } else {
            "E   Закрыть"
        }
    }
}
#[derive(Resource, Default)]
pub(crate) struct Home {
    doors: [Travel; 6],
    pub hint: Option<&'static str>,
}

impl Home {
    pub fn closed(&self) -> [f32; 3] {
        // Only exterior doors attenuate the sound of the garden.
        [self.doors[0].t, self.doors[1].t, self.doors[2].t]
    }
}
#[derive(Component)]
pub(crate) struct Leaf {
    open: Transform,
    which: usize,
}
impl Leaf {
    pub fn from_part(name: &str, open: Transform) -> Option<Self> {
        let which = match name {
            "slider-left" | "slider-right" => 0,
            "cookhouse-door" => 1,
            "banya-door" => 2,
            "bedroom-door" => 3,
            "shower-door" => 4,
            "steam-door" => 5,
            _ => return None,
        };
        Some(Self { open, which })
    }
    fn pose(&self, t: f32) -> Transform {
        let t = t * t * (3. - 2. * t);
        // A hinge lies on the jamb, which need not coincide with the centre
        // line of the leaf. The layout stores each door at its open stop.
        let (x, z, degrees): (f32, f32, f32) = match self.which {
            0 => return self.open * Transform::from_xyz(1.4505 * t, 0., 0.),
            1 => (0.093, 0.585, 166.),
            2 => (0., 0.585, -90.),
            3 => (-0.072, 0.5623341, -163.),
            _ => (0., 0.47, 90.),
        };
        let hinge = self.open.transform_point(Vec3::new(x, 0., z));
        let spin = Quat::from_rotation_y(degrees.to_radians() * t);
        Transform::from_translation(hinge + spin * (self.open.translation - hinge))
            .with_rotation(spin * self.open.rotation)
    }
}

pub(crate) fn install(app: &mut App) {
    app.init_resource::<Home>()
        .init_resource::<Pictures>()
        .add_systems(Startup, wire)
        .add_systems(
            Update,
            (doors, paint)
                .chain()
                .after(crate::handling::drag)
                .before(crate::present),
        )
        .add_systems(PostUpdate, cable.before(TransformSystems::Propagate));
}
pub(crate) fn near(w: &Walk, rules: &crate::RoomRules) -> Option<usize> {
    if (w.position.y - WINDOWS).abs() < 1.77 && w.position.x.abs() < 2.45 {
        return Some(0);
    }
    let look = w.camera().forward().xz().normalize_or_zero();
    let candidates = [
        (1, garden::KITCHEN, rules.kitchen_door),
        (2, garden::BATH, |d| d < 1.9),
        (3, Vec2::new(-1.992, 5.135), |d| d < 1.92),
        (4, garden::SHOWER, |d| d < 1.5),
        (5, garden::STEAM, |d| d < 1.5),
    ];
    candidates
        .into_iter()
        .filter_map(|(id, center, in_reach)| {
            let v = center - w.position;
            let dist = v.length();
            in_reach(dist).then_some((id, dist * (1. - 0.83 * look.dot(v.normalize_or_zero()))))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

fn doors(
    mut home: ResMut<Home>,
    (walk, lib, hands, rules): (Res<Walk>, Res<Library>, Res<Hands>, Res<crate::RoomRules>),
    time: Res<Time>,
    (window, keys): (Single<&Window>, Res<ButtonInput<KeyCode>>),
    mut leaves: Query<(&Leaf, &Body, &mut Transform)>,
    obstacles: Query<(&Body, &GlobalTransform), Without<Leaf>>,
    ball: Query<&Transform, (With<ball::Ball>, Without<Leaf>)>,
) {
    home.hint = None;
    if keys.just_pressed(KeyCode::F5) {
        home.doors = default();
        return;
    }
    if lib.reading()
        || lib.confirming()
        || walk.opening.is_some()
        || walk.rest.is_some()
        || !window.focused
    {
        return;
    }
    let current = near(&walk, &rules)
        .filter(|_| hands.focus == Some(Action::Door))
        .map(|fallback| {
            // An open leaf can be closer to the next doorway than to its own.
            let eye = walk.camera();
            let ray = Ray3d::new(eye.translation, eye.forward());
            leaves
                .iter()
                .filter_map(|(leaf, body, pose)| {
                    body.hit(*pose, ray)
                        .filter(|d| *d <= 2.35)
                        .map(|d| (leaf.which, d))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(fallback, |(id, _)| id)
        });
    if let Some(i) = current
        && !hands.busy()
    {
        if hands.fired == Some(Action::Door) {
            home.doors[i].closing = !home.doors[i].closing;
        }
        home.hint = Some(home.doors[i].label());
    }
    for i in 0..home.doors.len() {
        let travel = home.doors[i];
        let next = travel.step(time.delta_secs().min(0.066));
        if next == travel.t {
            continue;
        }
        // Sweep at most two centimetres at a time, keeping both sliding
        // panels synchronised if either one is obstructed.
        let steps = ((next - travel.t).abs() * 160.).ceil() as i32;
        let stopped = leaves
            .iter()
            .filter(|(l, ..)| l.which == i)
            .any(|(leaf, b, _)| {
                (1..=steps).any(|j| {
                    let pose = leaf.pose(travel.t.lerp(next, j as f32 / steps as f32));
                    b.blocks(pose, walk.position, RADIUS)
                        || ball
                            .iter()
                            .any(|at| ball::overlap(at.translation, *b, pose).is_some())
                        || obstacles
                            .iter()
                            .any(|(shape, at)| b.overlaps(pose, *shape, at.compute_transform()))
                })
            });
        if stopped {
            if current == Some(i) {
                home.hint = Some("Проход занят    ·    E   Изменить направление");
            }
            continue;
        }
        home.doors[i].t = next;
        for (leaf, _, mut pose) in &mut leaves {
            if leaf.which == i {
                pose.set_if_neq(leaf.pose(next));
            }
        }
    }
}

#[derive(Component)]
struct Wire;
fn wire(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Wire,
        Mesh3d(meshes.add(Cuboid::new(0.041, 0.032, 1.))),
        MeshMaterial3d(mats.add(StandardMaterial {
            base_color: Color::srgb(0.24, 0.25, 0.25),
            ..default()
        })),
    ));
}
fn cable(
    roots: Query<(&Object, &Transform), Without<Wire>>,
    mut wire: Single<&mut Transform, With<Wire>>,
) {
    let Some((_, t)) = roots.iter().find(|(o, _)| o.0 == "workbench") else {
        return;
    };
    let a = crate::lift::OUTLET + Vec3::X * 0.08;
    let b = crate::lift::cable_end(*t);
    wire.set_if_neq(
        Transform::from_translation(a.midpoint(b))
            .looking_at(b, Vec3::Y)
            .with_scale(Vec3::new(1., 1., a.distance(b) + 0.03)),
    );
}

// Keep per-frame imports next to the executable. No source path, EXIF,
// full-size scan or external file dependency survives the import.
use std::{path::PathBuf, thread::JoinHandle};
type Import = Result<Option<image::DynamicImage>, &'static str>;
#[derive(Resource, Default)]
pub(crate) struct Pictures {
    frames: [Option<Handle<StandardMaterial>>; 2],
    photos: [Option<Handle<Image>>; 2],
    jobs: [Option<JoinHandle<Import>>; 2],
    error: Option<(&'static str, f32)>,
}
fn photo_path(i: usize) -> Option<PathBuf> {
    (!cfg!(test))
        .then(|| {
            std::env::current_exe()
                .ok()
                .map(|p| p.with_file_name(format!("picture-{i}.png")))
        })
        .flatten()
}
fn photo(file: PathBuf, i: usize) -> Import {
    let failure = "Не удалось прочитать изображение";
    let mut reader = image::ImageReader::open(file).map_err(|_| failure)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder().map_err(|_| failure)?;
    let orientation = decoder.orientation().ok();
    let mut image = image::DynamicImage::from_decoder(decoder).map_err(|_| failure)?;
    if let Some(o) = orientation {
        image.apply_orientation(o);
    }
    let w = if i == 0 { 1172 } else { 1418 };
    Ok(Some(image.resize_to_fill(
        w,
        1536,
        image::imageops::FilterType::Lanczos3,
    )))
}
impl Pictures {
    pub(crate) fn register(&mut self, mat: &Handle<StandardMaterial>, i: usize) {
        self.frames[i] = Some(mat.clone());
        if let Some(file) = photo_path(i).filter(|p| p.is_file())
            && self.jobs[i].is_none()
        {
            self.jobs[i] = Some(std::thread::spawn(move || photo(file, i)));
        }
    }
}
pub(crate) fn frame(w: &Walk) -> Option<usize> {
    let cam = w.camera();
    let ray = Ray3d::new(cam.translation, cam.forward());
    [
        (4.39, 2., 0.20, 1.12, 1.47),
        (-1.487, 1.83, 6.57, 0.899, 0.974),
    ]
    .into_iter()
    .enumerate()
    .find_map(|(i, (x, y, z, width, height))| {
        let side = if i == 0 {
            cam.translation.x > 1.92
        } else {
            cam.translation.x < -1.42
        };
        let t = (x - ray.origin.x) / ray.direction.x;
        let p = ray.get_point(t);
        (side
            && (0.01..2.62).contains(&t)
            && (p.z - z).abs() < width * 0.54
            && (p.y - y).abs() < height * 0.54)
            .then_some(i)
    })
}
fn paint(
    w: Res<Walk>,
    mut home: ResMut<Home>,
    mut pictures: ResMut<Pictures>,
    (window, hands): (Single<&Window>, Res<Hands>),
    lib: Res<Library>,
    time: Res<Time>,
    (mut images, mut materials): (ResMut<Assets<Image>>, ResMut<Assets<StandardMaterial>>),
) {
    for i in 0..2 {
        if pictures.jobs[i]
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            match pictures.jobs[i]
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err("Не удалось загрузить фото"))
            {
                Ok(Some(img)) => {
                    let h = images.add(Image::from_dynamic(img, true, default()));
                    pictures.photos[i] = Some(h.clone());
                    if let Some(handle) = &pictures.frames[i]
                        && let Some(mut m) = materials.get_mut(handle)
                    {
                        m.base_color = Color::WHITE;
                        m.base_color_texture = Some(h);
                    }
                }
                Ok(None) => {}
                Err(msg) => pictures.error = Some((msg, 3.)),
            }
        }
    }
    if lib.reading() || lib.confirming() || w.opening.is_some() || !window.focused {
        return;
    }
    if let Some((msg, remain)) = pictures.error {
        pictures.error = (remain > 0.).then_some((msg, remain - time.delta_secs()));
        home.hint = Some(msg);
    } else if hands.focus == Some(Action::Picture)
        && let Some(i) = frame(&w)
        && pictures.jobs.iter().all(Option::is_none)
    {
        home.hint = Some("E   Установить фото в рамку");
        if hands.fired == Some(Action::Picture) {
            pictures.jobs[i] = Some(std::thread::spawn(move || {
                let Some(path) = crate::library::pick_file(true)? else {
                    return Ok(None);
                };
                let img = photo(path, i)?;
                if let (Some(out), Some(im)) = (photo_path(i), &img) {
                    let tmp = out.with_extension("new.png");
                    im.save(&tmp)
                        .and_then(|_| std::fs::rename(tmp, out).map_err(image::ImageError::IoError))
                        .map_err(|_| "Не удалось сохранить фото рядом с приложением")?;
                }
                Ok(img)
            }));
        }
    }
}

#[test]
fn doors_meet_and_hinge_stays_still() {
    let layout: serde_json::Value =
        serde_json::from_str(include_str!("../assets/world/layout.json")).unwrap();
    let mut count = 0;
    for item in layout.as_array().unwrap() {
        let name = item["id"].as_str().unwrap();
        let at: [f32; 3] = serde_json::from_value(item["at"].clone()).unwrap();
        let yaw = item["yaw"].as_f64().unwrap() as f32;
        let open = Transform::from_translation(at.into())
            .with_rotation(Quat::from_rotation_y(yaw.to_radians()));
        let Some(leaf) = Leaf::from_part(name, open) else {
            continue;
        };
        let (target, pivot) = match name {
            "slider-left" | "slider-right" => {
                (Vec2::new(0.7695 * at[0].signum(), -1.876), Vec3::ZERO)
            }
            "cookhouse-door" => (Vec2::new(-13.07, -5.5), Vec3::new(0.093, 0., 0.585)),
            "banya-door" => (Vec2::new(6.57, -3.72), Vec3::Z * 0.585),
            "shower-door" => (garden::SHOWER, Vec3::Z * 0.47),
            "steam-door" => (garden::STEAM, Vec3::Z * 0.47),
            "bedroom-door" => (Vec2::new(-1.992, 5.135), Vec3::new(-0.072, 0., 0.5623341)),
            _ => unreachable!(),
        };
        let closed = leaf.pose(1.);
        assert!(
            closed.translation.xz().distance(target) < 0.002,
            "{name} {closed:?}"
        );
        if pivot != Vec3::ZERO {
            for i in 0..=50 {
                assert!(
                    leaf.pose(i as f32 / 50.)
                        .transform_point(pivot)
                        .distance(open.transform_point(pivot))
                        < 0.001
                );
            }
        }
        count += 1;
    }
    assert_eq!(count, 7);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handling::Motion;
    use crate::walk::Light;
    use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};
    fn frames(app: &mut App, n: usize) {
        for _ in 0..n {
            app.update();
        }
    }
    fn toggle(app: &mut App) {
        let w = app.world_mut();
        w.resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyE);
        w.run_system_once(crate::handling::drag).unwrap();
        assert_eq!(w.resource::<Hands>().fired, Some(Action::Door));
        w.run_system_once(doors).unwrap();
        w.resource_mut::<ButtonInput<KeyCode>>()
            .reset(KeyCode::KeyE);
        frames(app, 23);
    }
    fn object(app: &mut App, name: &str) -> Entity {
        let w = app.world_mut();
        w.query::<(Entity, &Object)>()
            .iter(w)
            .find(|(_, o)| o.0 == name)
            .unwrap()
            .0
    }
    fn set(app: &mut App, id: Entity, p: Vec3) {
        app.world_mut()
            .entity_mut(id)
            .remove::<ChildOf>()
            .insert(Transform::from_translation(p));
        // Like a hand release, expose the world pose before the next fixed tick.
        app.update();
        app.world_mut().entity_mut(id).insert(Motion::default());
    }
    fn position(app: &App, id: Entity) -> Vec3 {
        app.world()
            .get::<GlobalTransform>(id)
            .unwrap()
            .translation()
    }
    fn shot(app: &mut App, handle: &Handle<Image>, name: &str, eye: Vec3, at: Vec3, light: Light) {
        {
            let mut w = app.world_mut().resource_mut::<Walk>();
            w.position = eye.xz();
            w.eye = eye.y - garden::level(eye.xz());
            let d = at - eye;
            w.yaw = (-d.x).atan2(-d.z);
            w.pitch = d.y.atan2(d.xz().length());
            w.hud = false;
            w.light = light;
        }
        frames(app, 17);
        crate::preview::snapshot(app, handle)
            .try_into_dynamic()
            .unwrap()
            .into_rgb8()
            .save(format!("target/preview/cottage-{name}.png"))
            .unwrap();
    }

    #[test]
    fn shorter_kitchen_reach_does_not_change_the_bath_door() {
        let mut rules = crate::interactions::RULES;
        let mut w = Walk {
            position: garden::KITCHEN - Vec2::X * 1.75,
            ..default()
        };
        assert_eq!(near(&w, &rules), Some(1));
        rules.kitchen_door = |distance| distance < 1.60;
        assert_eq!(near(&w, &rules), None);
        w.position = garden::KITCHEN - Vec2::X * 1.45;
        assert_eq!(near(&w, &rules), Some(1));
        w.position = garden::BATH - Vec2::X * 1.75;
        assert_eq!(near(&w, &rules), Some(2));
    }

    #[test]
    #[ignore = "kitchen door and bench in the loaded cookhouse"]
    fn check_kitchen_rules() {
        let (mut app, _) = crate::preview::loaded_offscreen();
        app.world_mut().spawn(crate::preview::window());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 25.),
        ));
        {
            let mut walk = app.world_mut().resource_mut::<Walk>();
            walk.position = garden::KITCHEN - Vec2::X * 1.75;
            walk.yaw = -std::f32::consts::FRAC_PI_2;
            walk.pitch = 0.;
        }
        frames(&mut app, 6);
        assert_eq!(app.world().resource::<Hands>().focus, Some(Action::Door));
        app.world_mut()
            .resource_mut::<crate::RoomRules>()
            .kitchen_door = |distance| distance < 1.60;
        crate::preview::tap(&mut app, KeyCode::KeyE);
        let w = app.world();
        assert_ne!(w.resource::<Hands>().focus, Some(Action::Door));
        assert_eq!(w.resource::<Home>().closed()[1], 0.);
        app.world_mut().resource_mut::<Walk>().position = garden::KITCHEN - Vec2::X * 1.45;
        toggle(&mut app);
        // The player is within reach but in the leaf's path. Step aside.
        let progress = app.world().resource::<Home>().closed()[1];
        assert!(progress > 0. && progress < 1.);
        app.world_mut().resource_mut::<Walk>().position = garden::KITCHEN + Vec2::new(-1.3, 0.64);
        frames(&mut app, 23);
        assert_eq!(app.world().resource::<Home>().closed()[1], 1.);
        toggle(&mut app);
        assert_eq!(app.world().resource::<Home>().closed()[1], 0.);
        {
            let mut walk = app.world_mut().resource_mut::<Walk>();
            walk.position = Vec2::new(-16.29, -3.47);
            let dir = Vec3::new(-14.94, -1.55, -3.437) - walk.camera().translation;
            walk.yaw = (-dir.x).atan2(-dir.z);
            walk.pitch = dir.y.atan2(dir.xz().length());
        }
        crate::preview::tap(&mut app, KeyCode::KeyE);
        frames(&mut app, 35);
        assert!(app.world().resource::<Walk>().rest.is_some());
        crate::preview::tap(&mut app, KeyCode::KeyE);
        frames(&mut app, 40);
        assert!(app.world().resource::<Walk>().rest.is_none());
    }

    #[test]
    #[ignore = "native resolution cottage: doors, support contacts, photo frames and lights"]
    fn walk_home() {
        let (mut app, handle) = crate::preview::loaded_offscreen();
        app.world_mut().spawn(crate::preview::window());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 25.),
        ));
        frames(&mut app, 6);
        for (i, (p, away, name)) in [
            (Vec2::new(0., WINDOWS), Vec2::new(0., 1.43), "panes"),
            (garden::KITCHEN, Vec2::new(1.37, 0.), "cookhouse-door"),
            (garden::BATH, Vec2::new(-1.42, 0.), "banya-door"),
            (
                Vec2::new(-1.992, 5.135),
                Vec2::new(0., -1.58),
                "bedroom-door",
            ),
            (garden::SHOWER, Vec2::new(0.8, 0.), "shower-door"),
            (garden::STEAM, Vec2::new(0., 0.69), "steam-door"),
        ]
        .into_iter()
        .enumerate()
        {
            let near = p + away;
            app.world_mut().resource_mut::<Walk>().position = p;
            toggle(&mut app);
            assert!(app.world().resource::<Home>().doors[i].t < 1.);
            assert!(
                app.world().resource::<Walk>().room.clear(p),
                "blocked at {name}"
            );
            app.world_mut().resource_mut::<Walk>().position = near;
            frames(&mut app, 22);
            assert_eq!(app.world().resource::<Home>().doors[i].t, 1., "door {i}");
            assert!(!app.world().resource::<Walk>().room.clear(p));
            shot(
                &mut app,
                &handle,
                name,
                Vec3::new(near.x, garden::level(near) + 1.55, near.y),
                Vec3::new(p.x, garden::level(p) + 1.18, p.y),
                Light::Day,
            );
            toggle(&mut app);
            assert!(
                app.world().resource::<Walk>().room.clear(p),
                "blocked at {name}"
            );
            assert_eq!(app.world().resource::<Home>().doors[i].t, 0.);
        }
        shot(
            &mut app,
            &handle,
            "office",
            Vec3::new(-2.154, 1.446, 1.249),
            Vec3::new(-2.677, 1.007, 0.055),
            Light::Day,
        );
        shot(
            &mut app,
            &handle,
            "library",
            Vec3::new(2.625, 1.419, 6.99),
            Vec3::new(5.11, 1.14, 7.22),
            Light::Day,
        );
        shot(
            &mut app,
            &handle,
            "lounge",
            Vec3::new(0.978, 1.586, 7.705),
            Vec3::new(-0.066, 0.994, 4.67),
            Light::Day,
        );
        let book = object(&mut app, "notebook");
        let phone = object(&mut app, "phone");
        set(&mut app, book, Vec3::new(0., 0.162, 1.2));
        frames(&mut app, 13);
        let at = position(&app, book);
        assert!(at.y < 0.001, "book {at}");
        set(&mut app, phone, at + Vec3::Y * 0.15);
        frames(&mut app, 17);
        assert_eq!(
            app.world().get::<ChildOf>(phone).map(ChildOf::parent),
            Some(book)
        );
        assert!((position(&app, phone).y - at.y - 0.015).abs() < 0.001);
        set(&mut app, phone, at + Vec3::new(0.164, 0.084, 0.));
        frames(&mut app, 30);
        assert!(position(&app, phone).x > 0.184);
        assert!(position(&app, phone).y < 0.001);
        set(&mut app, book, Vec3::new(0., 1.24, -5.985));
        frames(&mut app, 42);
        let landed = position(&app, book);
        assert!(
            landed.y < 0.001 && (landed.z + 5.985).abs() > 0.13,
            "on rail {landed}"
        );
        let dresser = object(&mut app, "cabinet");
        let loads = ["vase-a", "vase-b", "flowers"].map(|name| {
            let id = object(&mut app, name);
            (id, *app.world().get::<Transform>(id).unwrap())
        });
        for direction in [-1., 1., -1.] {
            {
                let mut pose = app.world_mut().get_mut::<Transform>(dresser).unwrap();
                pose.translation.z += direction * 0.18;
                pose.rotate_y(direction * 0.11);
            }
            frames(&mut app, 4);
            for (id, local) in loads {
                assert_eq!(app.world().get::<ChildOf>(id).unwrap().parent(), dresser);
                assert_eq!(*app.world().get::<Transform>(id).unwrap(), local);
                let world = app.world().get::<GlobalTransform>(dresser).unwrap();
                assert!(
                    position(&app, id).distance(world.transform_point(local.translation)) < 0.001
                );
            }
        }
        let pics = app.world().resource::<Pictures>();
        assert!(pics.frames.iter().all(Option::is_some));
        shot(
            &mut app,
            &handle,
            "kitchen",
            Vec3::new(-13.82, -0.51, -6.31),
            Vec3::new(-17.3, -1.03, -5.3),
            Light::Day,
        );
        shot(
            &mut app,
            &handle,
            "tv",
            Vec3::new(0., 1.115, 5.226),
            Vec3::new(0.02, 1.37, 8.5),
            Light::Day,
        );
        shot(
            &mut app,
            &handle,
            "tower",
            Vec3::new(-2.87, 0.35, 0.76),
            Vec3::new(-3.42, 0.451, -0.03),
            Light::Day,
        );
        shot(
            &mut app,
            &handle,
            "sleep",
            Vec3::new(-1.966, 1.49, 5.47),
            Vec3::new(-3.11, 1.21, 7.832),
            Light::Dusk,
        );
        shot(
            &mut app,
            &handle,
            "night",
            Vec3::new(-10.75, -2.95, -13.27),
            Vec3::new(-14.19, -3.30, -11.15),
            Light::Dusk,
        );
        shot(
            &mut app,
            &handle,
            "first",
            Vec3::new(0., 1.55, -4.),
            Vec3::new(1.6, 1.76, -12.45),
            Light::Dawn,
        );
        shot(
            &mut app,
            &handle,
            "garden",
            Vec3::new(-10.75, -2.95, -13.27),
            Vec3::new(-14.19, -3.30, -11.15),
            Light::Day,
        );
        let profile = app.world_mut().resource_mut::<Pictures>().into_inner();
        profile.jobs[1] = Some(std::thread::spawn(|| photo("assets/desktop.png".into(), 1)));
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while app.world().resource::<Pictures>().jobs[1].is_some() {
            assert!(std::time::Instant::now() < limit);
            app.update();
        }
        let frames = app.world().resource::<Pictures>();
        assert!(frames.photos[1].is_some(), "{:?}", frames.error);
        shot(
            &mut app,
            &handle,
            "photo",
            Vec3::new(-3.618, 1.61, 6.52),
            Vec3::new(-1.48, 1.83, 6.57),
            Light::Day,
        );
    }
}
