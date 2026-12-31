//! Door motion stays on the same entities as the collider and the mesh.
//! A blocked panel can always be reversed by a second key press.
use crate::{
    garden,
    handling::{Action, Hands, ball},
    library::Library,
    walk::{BACK, RADIUS, WINDOWS, Walk},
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
    doors: [Travel; 8],
    pub hint: Option<&'static str>,
}

impl Home {
    pub fn closed(&self) -> [f32; 4] {
        // Only exterior doors attenuate the sound of the garden.
        [0, 1, 4, 5].map(|i| self.doors[i].t)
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
            "door" => 0,
            "slider-left" | "slider-right" => 1,
            "bedroom-door" => 2,
            "library-door" => 3,
            "cookhouse-door" => 4,
            "banya-door" => 5,
            "shower-door" => 6,
            "steam-door" => 7,
            _ => return None,
        };
        Some(Self { open, which })
    }
    fn pose(&self, t: f32) -> Transform {
        let t = t * t * (3. - 2. * t);
        // Local pin centres. The projecting barrels let the two interior
        // doors fold right back along the wall while seating in the rebate.
        let (offset, radius, degrees): (f32, f32, f32) = match self.which {
            0 => (-0.058, 0.625, 90.),
            2 => (-0.043, 0.558, 163.),
            3 => (-0.043, 0.459, 163.),
            4 => (0., 0.585, -90.),
            5 => (0., 0.585, 90.),
            6 | 7 => (0., 0.47, -90.),
            _ => return self.open * Transform::from_xyz(crate::walk::OPENING * t, 0., 0.),
        };
        let hinge = self.open.transform_point(Vec3::new(offset, 0., radius));
        let spin = Quat::from_rotation_y(-degrees.to_radians() * t);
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
pub(crate) fn near(w: &Walk) -> Option<usize> {
    if (w.position.y - WINDOWS).abs() < 1.77 && w.position.x.abs() < 2.45 {
        return Some(1);
    }
    // Several doors share a hall. In the overlap, favour the
    // opening the player is facing. Keep the door in reach during a swing.
    let look = w.camera().forward().xz().normalize_or_zero();
    [
        (0, Vec2::new(garden::DOOR, BACK), 1.86),
        (2, Vec2::new(-1.992, 5.135), 1.92),
        (3, Vec2::new(3.31, 6.99), 1.8),
        (4, Vec2::new(-13.07, -5.50), 1.78),
        (5, Vec2::new(6.57, -3.72), 1.64),
        (6, Vec2::new(9.57, -3.87), 1.53),
        (7, Vec2::new(8.40, -2.52), 1.43),
    ]
    .into_iter()
    .filter_map(|(id, center, reach)| {
        let v = center - w.position;
        let dist = v.length();
        (dist < reach).then_some((id, dist * (1. - 0.83 * look.dot(v.normalize_or_zero()))))
    })
    .min_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(id, _)| id)
}

fn doors(
    mut home: ResMut<Home>,
    (walk, lib, hands): (Res<Walk>, Res<Library>, Res<Hands>),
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
    let current = near(&walk)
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
                        if i == 1 {
                            use bevy::math::Affine2;
                            m.uv_transform = Affine2::from_scale(Vec2::new(1. / 0.43, 1.))
                                * Affine2::from_translation(Vec2::new(-0.285, 0.));
                        }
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
    let from_layout = |name| {
        let (open, body) = crate::world::baked_door(name);
        (Leaf::from_part(name, open).unwrap(), body)
    };
    for (name, side) in [("slider-left", -1.), ("slider-right", 1.)] {
        let (leaf, body) = from_layout(name);
        assert!(leaf.open.translation.x.abs() + body.half().x < 2.997);
        assert!(leaf.open.translation.y + body.half().y * 2. < 2.546);
        let edge = leaf.pose(1.).translation.x * side - body.half().x;
        assert!((0.0..0.001).contains(&edge));
    }
    // From the casing geometry, in metres. Only check lateral clearance
    // inside the jamb, since open room doors fold back along the wall.
    #[rustfmt::skip]
    let openings = [
        // leaf, local pin, closed centre, spans X, clear half-width, depth, lintel
        ("door",          [-0.058,0.,0.625], [  2.46,  8.968], true,  0.650,  8.8925..=9.082, 2.3605),
        ("bedroom-door",  [-0.043,0.,0.558], [ -1.992, 5.077], true,  0.564,   5.050..=5.220, 2.364),
        ("library-door",  [-0.043,0.,0.459], [  3.252, 6.99 ], false, 0.466,   3.225..=3.395, 2.364),
        ("cookhouse-door",[0.,0.,0.585],     [-13.07, -5.50 ], false, 0.62,  -13.14..=-13.00, 0.22),
        ("banya-door",    [0.,0.,0.585],     [  6.57, -3.72 ], false, 0.62,    6.50..=6.64,   2.26),
        ("shower-door",   [0.,0.,0.47],      [  9.57, -3.87 ], false, 0.51,    9.51..=9.63,   2.12),
        ("steam-door",    [0.,0.,0.47],      [  8.40, -2.52 ], true,  0.51,   -2.58..=-2.46,  2.12),
    ];
    for (name, pin, [x, z], along_x, half_width, jamb, lintel) in openings {
        let (leaf, body) = from_layout(name);
        let closed = leaf.pose(1.);
        let center = Vec2::new(x, z);
        assert!(closed.translation.y + body.half().y * 2. < lintel, "{name}");
        assert!(closed.translation.xz().distance(center) < 0.0001, "{name}");
        assert!(body.blocks(closed, center, RADIUS), "{name}");
        assert!(!body.blocks(leaf.open, center, RADIUS), "{name}");
        let hinge = leaf.open.transform_point(pin.into());
        for i in 0..=160 {
            let pose = leaf.pose(i as f32 / 160.);
            assert!(
                pose.transform_point(pin.into()).distance(hinge) < 0.0001,
                "{name}"
            );
            for a in [-1., 1.] {
                for b in [-1., 1.] {
                    let p = pose.transform_point(body.half() * Vec3::new(a, 0., b));
                    let (lateral, depth) = if along_x {
                        (p.x - x, p.z)
                    } else {
                        (p.z - z, p.x)
                    };
                    let inside = jamb.contains(&depth);
                    assert!(i != 160 || inside, "{name} outside jamb {p}");
                    assert!(
                        !inside || lateral.abs() < half_width,
                        "{name} clips casing {i} {p}"
                    );
                }
            }
        }
    }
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

    fn door_scene() -> (App, Handle<Image>) {
        let size = crate::EXPERIMENT_SIZE;
        let (mut app, image) = crate::preview::loaded_profile(None, size);
        app.world_mut().spawn(Window {
            focused: true,
            resolution: (size.x, size.y).into(),
            ..default()
        });
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 25.),
        ));
        frames(&mut app, 8);
        (app, image)
    }

    #[test]
    #[ignore = "inspect open and closed leaves with real input and loaded geometry"]
    fn door_fit() {
        let (mut app, image) = door_scene();
        for (i, (name, x, z, dx, dz, base)) in [
            ("entry", 2.46, 8.968, 0., -1.82, 0.),
            ("terrace", 0., -1.876, 0., 1.62, 0.),
            ("bedroom", -1.992, 5.077, 0., -1.73, 0.),
            ("library", 3.252, 6.99, -1.37, -0.83, 0.),
            ("kitchen", -13.07, -5.50, -1.53, 0., -2.04),
            ("banya", 6.57, -3.72, -1.51, 0., 0.),
            ("shower", 9.57, -3.87, -1.26, 0., 0.),
            ("steam", 8.40, -2.52, 0., -1.29, 0.),
        ]
        .into_iter()
        .enumerate()
        {
            let at = Vec3::new(x, base + 1.15, z);
            // Step back for both photos to fit the lintel and the sill in
            // the normal game lens. Approach the handle for the actual E press.
            let eye = at + Vec3::new(dx, 0., dz).normalize() * 2.38 + Vec3::Y * 0.16;
            let approach = |app: &mut App| {
                let mut walk = app.world_mut().resource_mut::<Walk>();
                walk.position = Vec2::new(x + dx, z + dz);
                walk.eye = 1.50;
                let d = at - walk.camera().translation;
                walk.pitch = d.y.atan2(d.xz().length());
                assert_eq!(near(&walk), Some(i), "{name}");
            };
            shot(
                &mut app,
                &image,
                &format!("{name}-open"),
                eye,
                at,
                Light::Day,
            );
            approach(&mut app);
            let walk = app.world().resource::<Walk>();
            assert!(walk.room.clear(at.xz()), "open {name}");
            toggle(&mut app);
            assert_eq!(
                app.world().resource::<Home>().doors[i].t,
                1.,
                "close {name}"
            );
            assert!(
                !app.world().resource::<Walk>().room.clear(at.xz()),
                "closed {name}"
            );
            shot(
                &mut app,
                &image,
                &format!("{name}-closed"),
                eye,
                at,
                Light::Day,
            );
            approach(&mut app);
            toggle(&mut app);
            assert_eq!(
                app.world().resource::<Home>().doors[i].t,
                0.,
                "reopen {name}"
            );
            assert!(
                app.world().resource::<Walk>().room.clear(at.xz()),
                "exit {name}"
            );
        }
    }

    #[test]
    #[ignore = "courtyard doors with actual E handling at 3440 x 1440"]
    fn courtyard_doors() {
        let (mut app, image) = door_scene();
        for (i, threshold, inside, outside) in [
            (
                4,
                Vec2::new(-13.07, -5.50),
                Vec2::NEG_X * 1.53,
                Vec2::X * 0.86,
            ),
            (
                5,
                Vec2::new(6.57, -3.72),
                Vec2::X * 1.09,
                Vec2::NEG_X * 1.51,
            ),
            (
                6,
                Vec2::new(9.57, -3.87),
                Vec2::X * 0.81,
                Vec2::NEG_X * 1.26,
            ),
            (
                7,
                Vec2::new(8.40, -2.52),
                Vec2::Y * 0.64,
                Vec2::NEG_Y * 1.29,
            ),
        ] {
            for offset in [inside, outside] {
                let mut walk = app.world_mut().resource_mut::<Walk>();
                walk.position = threshold + offset;
                walk.yaw = offset.x.atan2(offset.y);
                walk.pitch = 0.;
                assert!(walk.room.clear(walk.position), "approach {i} {offset}");
                assert!(walk.room.clear(threshold), "open {i}");
                assert_eq!(near(&walk), Some(i));
                toggle(&mut app);
                assert_eq!(
                    app.world().resource::<Home>().doors[i].t,
                    1.,
                    "close {i} {offset}"
                );
                assert!(!app.world().resource::<Walk>().room.clear(threshold));
                toggle(&mut app);
                assert_eq!(
                    app.world().resource::<Home>().doors[i].t,
                    0.,
                    "open {i} {offset}"
                );
                assert!(app.world().resource::<Walk>().room.clear(threshold));
            }
        }
        for (name, light) in [("steam-day", Light::Day), ("steam-dusk", Light::Dusk)] {
            let w = app.world_mut();
            let mut walk = w.resource_mut::<Walk>();
            walk.position = Vec2::new(9.57, -1.71);
            walk.light = light;
            walk.yaw = 1.601593;
            walk.pitch = -0.27;
            walk.hud = false;
            frames(&mut app, 15);
            let before = crate::preview::snapshot(&mut app, &image)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            let w = app.world_mut();
            w.resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyE);
            w.run_system_once(crate::handling::drag).unwrap();
            w.resource_mut::<ButtonInput<KeyCode>>()
                .reset(KeyCode::KeyE);
            assert_eq!(w.resource::<Hands>().fired, Some(Action::Steam));
            frames(&mut app, 22);
            assert!(app.world().resource::<Walk>().steam > 0.);
            let after = crate::preview::snapshot(&mut app, &image)
                .try_into_dynamic()
                .unwrap()
                .into_rgb8();
            after.save(format!("target/preview/{name}.png")).unwrap();
            let diff = (285..630)
                .flat_map(|y| (1450..1840).map(move |x| (x, y)))
                .map(|(x, y)| after.get_pixel(x, y)[1] as i32 - before.get_pixel(x, y)[1] as i32)
                .sum::<i32>() as f32
                / (345. * 390.);
            println!("{name} steam brightness change {diff}");
            assert!(
                (4.0..105.).contains(&diff),
                "invisible or overexposed steam, {name}"
            );
            frames(&mut app, 105);
            assert_eq!(app.world().resource::<Walk>().steam, 0.);
        }
    }

    #[test]
    #[ignore = "native resolution cottage: doors, support contacts, photo frames and lights"]
    fn walk_home() {
        let (mut app, handle) = crate::preview::loaded_offscreen();
        app.world_mut().spawn(Window {
            focused: true,
            resolution: (5120, 2160).into(),
            ..default()
        });
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f64(1. / 25.),
        ));
        frames(&mut app, 6);
        for (i, (p, away, name)) in [
            (Vec2::new(garden::DOOR, BACK), Vec2::new(0., -1.736), "door"),
            (Vec2::new(0., WINDOWS), Vec2::new(0., 1.43), "panes"),
            (
                Vec2::new(-1.992, 5.135),
                Vec2::new(0., -1.58),
                "bedroom-door",
            ),
            (
                Vec2::new(3.31, 6.99),
                Vec2::new(-1.37, -0.83),
                "library-door",
            ),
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
                Vec3::new(near.x, 1.55, near.y),
                Vec3::new(p.x, 1.18, p.y),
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
            Vec3::new(7.08, 1.53, -3.23),
            Vec3::new(10.62, 1.15, -3.78),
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
            Vec3::new(6.09, 1.09, -9.6),
            Vec3::new(7.7, 0.98, -12.56),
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
            Vec3::new(6.16, 1.26, -9.39),
            Vec3::new(7.82, 0.991, -12.46),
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
