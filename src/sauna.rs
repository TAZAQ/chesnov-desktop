//! A short burst above the stones. Reuse the same quads on every press.
use crate::{
    Walk, garden,
    handling::{self, Action, Hands},
};
use bevy::{
    light::NotShadowCaster,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

const STONES: Vec3 = Vec3::new(7.26, 1.14, -1.69);
const COUNT: usize = 10;

pub fn at_heater(w: &Walk, rules: &crate::RoomRules) -> bool {
    if !garden::banya(w.position)
        || w.position.y < garden::STEAM.y
        || w.position.x > garden::SHOWER.x
    {
        return false;
    }
    (rules.heater)(w.camera(), STONES)
}

#[derive(Component)]
struct Mist(usize);

pub fn install(app: &mut App) {
    app.add_systems(Startup, prepare)
        .add_systems(Update, steam.after(handling::drag));
}

fn prepare(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let quad = meshes.add(Rectangle::default());
    let mut rgba = Vec::new();
    for z in 0..96 {
        for x in 0..96 {
            let p = (Vec2::new(x as f32, z as f32) - Vec2::splat(47.5)) / 47.5;
            let density = (1. - p.length_squared()).max(0.).powi(3)
                * (0.8 + 0.2 * (8. * p.x + (9. * p.y).sin()).sin());
            rgba.extend([255, 255, 255, (255. * density) as u8]);
        }
    }
    let map = images.add(Image::new(
        Extent3d {
            width: 96,
            height: 96,
            ..default()
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    ));
    for i in 0..COUNT {
        commands.spawn((
            Mist(i),
            Mesh3d(quad.clone()),
            NotShadowCaster,
            Visibility::Hidden,
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color_texture: Some(map.clone()),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            })),
        ));
    }
}

fn steam(
    time: Res<Time>,
    hands: Res<Hands>,
    walk: Res<Walk>,
    mut elapsed: Local<Option<f32>>,
    mut wisps: Query<(
        &Mist,
        &mut Visibility,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if hands.fired == Some(Action::Steam) && elapsed.is_none() {
        *elapsed = Some(0.);
    }
    let Some(t) = *elapsed else { return };
    let rotation = walk.camera().rotation;
    for (mist, mut visible, mut pose, mat) in &mut wisps {
        let i = mist.0 as f32;
        let age = (t - i * 0.095) / 2.4;
        if !(0.0..1.).contains(&age) {
            visible.set_if_neq(Visibility::Hidden);
            continue;
        }
        let phase = i * 2.4 + age * 2.2;
        let drift = Vec3::new(phase.sin(), 0., phase.cos()) * (0.13 + age * 0.14);
        pose.translation = STONES + drift + Vec3::Y * (1.13 * (1. - (1. - age).powi(2)));
        pose.rotation = rotation * Quat::from_rotation_z(phase);
        pose.scale = Vec3::splat(0.39 + 0.92 * age);
        let opacity = 0.33 * (age * 9.).min(1.) * (1. - age).powi(2);
        materials.get_mut(mat).unwrap().base_color = Color::srgba(0.96, 0.96, 0.99, opacity);
        visible.set_if_neq(Visibility::Inherited);
    }
    *elapsed = (t < 3.4).then_some(t + time.delta_secs());
}

#[test]
fn steam_needs_a_clear_view_from_the_hot_room() {
    let mut w = Walk {
        position: Vec2::new(8.35, -1.72),
        yaw: std::f32::consts::FRAC_PI_2,
        pitch: -0.36,
        ..default()
    };
    assert!(at_heater(&w, &crate::interactions::RULES));
    w.yaw = 0.;
    assert!(!at_heater(&w, &crate::interactions::RULES));
    w.position = Vec2::new(7.26, -2.96);
    w.yaw = std::f32::consts::PI;
    assert!(!at_heater(&w, &crate::interactions::RULES));
}

#[test]
#[ignore = "activate the heater through the interaction reticle"]
fn check_steam() {
    let (mut app, handle) = crate::preview::loaded_offscreen();
    app.world_mut().spawn(crate::preview::window());
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        std::time::Duration::from_secs_f64(1. / 30.),
    ));
    {
        let mut walk = app.world_mut().resource_mut::<Walk>();
        walk.position = Vec2::new(8.96, -1.69);
        walk.yaw = std::f32::consts::FRAC_PI_2;
        walk.pitch = -0.36;
    }
    for _ in 0..15 {
        app.update();
    }
    assert_eq!(app.world().resource::<Hands>().focus, Some(Action::Steam));
    app.world_mut().resource_mut::<crate::RoomRules>().heater = |eye, stones| {
        let d = stones - eye.translation;
        d.length() < 1.65 && eye.forward().dot(d.normalize_or_zero()) > 0.91
    };
    app.update();
    assert_ne!(app.world().resource::<Hands>().focus, Some(Action::Steam));
    app.world_mut().resource_mut::<Walk>().position = Vec2::new(8.35, -1.72);
    app.update();
    assert_eq!(app.world().resource::<Hands>().focus, Some(Action::Steam));
    crate::preview::tap(&mut app, KeyCode::KeyE);
    for _ in 0..28 {
        app.update();
    }
    let visible = |app: &mut App| {
        let w = app.world_mut();
        w.query_filtered::<&InheritedVisibility, With<Mist>>()
            .iter(w)
            .filter(|v| v.get())
            .count()
    };
    assert_eq!(visible(&mut app), COUNT);
    crate::preview::snapshot(&mut app, &handle)
        .try_into_dynamic()
        .unwrap()
        .into_rgb8()
        .save("target/preview/steam.png")
        .unwrap();
    for _ in 0..85 {
        app.update();
    }
    assert_eq!(visible(&mut app), 0);
}
