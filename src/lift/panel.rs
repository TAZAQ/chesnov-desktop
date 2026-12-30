//! The desk fascia and clickable HUD use the very same face and hit boxes.
use super::{Controller, Desk, Walk};
use bevy::{
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

const W: u32 = 640;
const H: u32 = 100;
const WIDTH: f32 = 0.123;
const HUD: Vec2 = Vec2::new(352., 55.);
const ORIGIN: Vec3 = Vec3::new(1.09, 0.713, 0.528);
const TILT: f32 = -0.5;
fn face() -> Transform {
    Transform::from_translation(ORIGIN).with_rotation(Quat::from_rotation_x(TILT))
        * Transform::from_xyz(0., 0., 0.02955)
}
pub fn collider() -> ([f32; 3], Vec3, f32) {
    (
        [0.13, 0.03, 0.058],
        ORIGIN - Quat::from_rotation_x(TILT) * Vec3::Y * 0.015,
        TILT,
    )
}

#[derive(Resource)]
struct Fascia(Handle<Image>);
#[derive(Component)]
struct Overlay;

pub fn install(app: &mut App) {
    let image = Image::new(
        Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0; (W * H * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        default(),
    );
    let tex = app.world_mut().resource_mut::<Assets<Image>>().add(image);
    app.insert_resource(Fascia(tex))
        .init_resource::<Controller>()
        .add_systems(Startup, |mut commands: Commands, tex: Res<Fascia>| {
            commands.spawn((
                Overlay,
                ImageNode::new(tex.0.clone()),
                Visibility::Hidden,
                Node {
                    position_type: PositionType::Absolute,
                    right: px(24.),
                    bottom: px(82.),
                    width: px(HUD.x),
                    height: px(HUD.y),
                    ..default()
                },
            ));
        })
        .add_systems(PostUpdate, refresh.after(crate::world::sync_room));
}

pub fn attach(commands: &mut Commands, parent: Entity, scale: f32) {
    commands.queue(move |world: &mut World| {
        let Some(tex) = world.get_resource::<Fascia>() else {
            return;
        };
        let mat = StandardMaterial {
            base_color_texture: Some(tex.0.clone()),
            unlit: true,
            ..default()
        };
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(mat);
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Rectangle::new(WIDTH, WIDTH * H as f32 / W as f32));
        world.spawn((
            ChildOf(parent),
            crate::world::Visual,
            NotShadowCaster,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_scale(Vec3::splat(scale)) * face(),
        ));
    });
}

#[cfg(test)]
pub(crate) fn check_clicks(world: &mut World) {
    let desk = world.resource::<Walk>().room.desk.unwrap();
    let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
    let window = world.query::<&Window>().single(world).unwrap();
    let (cam, t) = cameras.single(world).unwrap();
    let physical = desk.pose * Transform::from_scale(Vec3::splat(desk.scale)) * face();
    let origin = Vec2::new(window.width() - 24., window.height() - 82.) - HUD;
    for i in 0..6 {
        let u = (220. + 74. * i as f32) / W as f32;
        let p = physical.transform_point(Vec3::X * ((u - 0.5) * WIDTH));
        let cursor = cam.world_to_viewport(t, p).unwrap();
        assert_eq!(button(cursor, window, false, desk, Some((cam, t))), Some(i));
        assert_eq!(
            button(origin + HUD * Vec2::new(u, 0.5), window, true, desk, None),
            Some(i)
        );
    }
}

fn key_at(uv: Vec2) -> Option<usize> {
    let p = uv * Vec2::new(W as f32, H as f32);
    (0..6).find(|&i| (p.x - (220. + 74. * i as f32)).abs() <= 33. && (p.y - 50.).abs() <= 34.)
}
pub(super) fn button(
    cursor: Vec2,
    window: &Window,
    hud: bool,
    desk: Desk,
    camera: Option<(&Camera, &GlobalTransform)>,
) -> Option<usize> {
    if hud {
        let top_left = Vec2::new(window.width() - 24., window.height() - 82.) - HUD;
        if let Some(key) = key_at((cursor - top_left) / HUD) {
            return Some(key);
        }
    }
    let (cam, t) = camera?;
    let ray = cam.viewport_to_world(t, cursor).ok()?;
    let panel = (desk.pose * Transform::from_scale(Vec3::splat(desk.scale)) * face())
        .compute_affine()
        .inverse();
    let eye = panel.transform_point3(ray.origin);
    let direction = panel.transform_vector3(*ray.direction);
    if direction.z >= -0.001 || eye.z <= 0. {
        return None;
    }
    let hit = eye - direction * (eye.z / direction.z);
    key_at(Vec2::splat(0.5) + hit.xy() / Vec2::new(WIDTH, -WIDTH * H as f32 / W as f32))
}

#[derive(Clone, Copy, PartialEq)]
struct Display {
    cm: u16,
    selected: Option<usize>,
    memory: bool,
    blocked: bool,
}
fn refresh(
    w: Res<Walk>,
    ctrl: Res<Controller>,
    keys: Res<ButtonInput<KeyCode>>,
    tex: Res<Fascia>,
    mut images: ResMut<Assets<Image>>,
    mut overlay: Single<&mut Visibility, With<Overlay>>,
    mut last: Local<Option<Display>>,
) {
    overlay.set_if_neq(if w.hud && w.near_desk() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    let Some(desk) = w.room.desk else { return };
    let selected = if keys.pressed(KeyCode::PageUp) {
        Some(0)
    } else if keys.pressed(KeyCode::PageDown) {
        Some(1)
    } else {
        ctrl.held
            .or_else(|| ctrl.target.or(ctrl.saved.map(|s| s.0)).map(|k| k + 3))
    };
    let state = Display {
        cm: super::centimetres(desk.height()),
        selected,
        memory: ctrl.armed || ctrl.pending_m || ctrl.saved.is_some(),
        blocked: w.lift_blocked,
    };
    if *last != Some(state)
        && let Some(mut img) = images.get_mut(&tex.0)
        && let Some(data) = img.data.as_mut()
    {
        paint(data, state);
        *last = Some(state);
    }
}

type Ink = [u8; 4];
const MINT: Ink = [103, 242, 206, 255];
const AMBER: Ink = [255, 187, 86, 255];
const LIGHT: Ink = [221, 230, 235, 255];
struct Canvas<'a>(&'a mut [u8]);
impl Canvas<'_> {
    fn block(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32, ink: Ink) {
        for j in 0..h {
            let dy = (r - j.min(h - 1 - j)).max(0);
            let edge = r - ((r * r - dy * dy) as f32).sqrt().round() as i32;
            let from = ((y + j) * W as i32 + x + edge) as usize * 4;
            self.0[from..from + ((w - 2 * edge) * 4) as usize]
                .as_chunks_mut::<4>()
                .0
                .fill(ink);
        }
    }
    fn line(&mut self, (x, y): (i32, i32), (u, v): (i32, i32), ink: Ink) {
        let n = (u - x).abs().max((v - y).abs()).max(1);
        for k in 0..=n {
            self.block(
                x + (u - x) * k / n - 2,
                y + (v - y) * k / n - 2,
                5,
                5,
                2,
                ink,
            );
        }
    }
    fn digit(&mut self, x: i32, y: i32, n: usize, s: i32, ink: Ink) {
        let mask = [0x3f, 6, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 7, 0x7f, 0x6f][n];
        for (i, (a, b, flat)) in [
            (1, 0, true),
            (8, 1, false),
            (8, 10, false),
            (1, 18, true),
            (0, 10, false),
            (0, 1, false),
            (1, 9, true),
        ]
        .into_iter()
        .enumerate()
        {
            if mask & (1 << i) != 0 {
                let (w, h) = if flat { (8, 2) } else { (2, 9) };
                self.block(x + a * s, y + b * s, w * s, h * s, s - 1, ink);
            }
        }
    }
}
fn paint(data: &mut [u8], state: Display) {
    let mut c = Canvas(data);
    c.block(0, 0, 640, 100, 0, [24, 30, 36, 255]);
    c.block(8, 9, 168, 82, 9, [4, 17, 20, 255]);
    let ink = if state.blocked { AMBER } else { MINT };
    let cm = state.cm as usize;
    let x = if cm < 100 { 32 } else { 23 };
    if cm >= 100 {
        c.digit(x - 10, 20, 1, 3, ink);
    }
    c.digit(x + 26, 20, cm / 10 % 10, 3, ink);
    c.digit(x + 62, 20, cm % 10, 3, ink);
    // Compact cm mark next to the readout.
    let x = x + 99;
    for (a, b) in [
        ((0, 0), (10, 0)),
        ((0, 0), (0, 14)),
        ((0, 14), (10, 14)),
        ((17, 0), (17, 14)),
        ((17, 0), (33, 0)),
        ((25, 0), (25, 14)),
        ((33, 0), (33, 14)),
    ] {
        c.line((x + a.0, 60 + a.1), (x + b.0, 60 + b.1), ink);
    }
    for i in 0..6 {
        let x = 220 + 74 * i as i32;
        let active = state.selected == Some(i) || i == 2 && state.memory;
        let accent = if state.memory { AMBER } else { MINT };
        c.block(x - 32, 19, 64, 67, 13, [6, 10, 14, 255]);
        c.block(
            x - 32,
            15,
            64,
            66,
            13,
            if active { accent } else { [68, 76, 84, 255] },
        );
        c.block(
            x - 30,
            18,
            60,
            61,
            11,
            if active {
                [31, 62, 64, 255]
            } else {
                [44, 51, 59, 255]
            },
        );
        let color = if active { accent } else { LIGHT };
        match i {
            0 | 1 => {
                let d = if i == 0 { 8 } else { -8 };
                for a in [-16, 16] {
                    c.line((x + a, 48 + d), (x, 48 - d), color);
                }
            }
            2 => {
                for a in [-15, 15] {
                    c.line((x + a, 65), (x + a, 31), color);
                    c.line((x + a, 31), (x, 51), color);
                }
            }
            _ => c.digit(x - if i == 3 { 18 } else { 10 }, 28, i - 2, 2, color),
        }
    }
}
