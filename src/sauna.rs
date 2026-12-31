//! A short burst above the hot stones. The plume is a small local volume,
//! lit by the same window and lamp that light the steam room.
use crate::{walk::Walk, world::Body};
use bevy::{
    light::FogVolume,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

pub(crate) const STONES: Vec3 = Vec3::new(-6.06, 0.79, -13.51);
pub(crate) const DURATION: f32 = 4.8;

pub fn aimed(walk: &Walk) -> bool {
    if !crate::garden::banya(walk.position) || walk.position.y >= -12.74 {
        return false;
    }
    let camera = walk.camera();
    let ray = Ray3d::new(camera.translation, camera.forward());
    Body::fixed([0.75, 1.12, 0.78])
        .hit(Transform::from_xyz(-5.96, -0.10, STONES.z), ray)
        .is_some_and(|distance| distance < 2.15)
}

#[derive(Component)]
struct Steam;

pub fn install(app: &mut App) {
    app.add_systems(Startup, prepare)
        .add_systems(Update, rise.after(crate::handling::drag));
}

fn prepare(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    // Preload the density map with the other shaders. Both ends of the volume
    // taper to zero, so neither the stove nor the roof shows a box edge.
    const N: u32 = 48;
    let mut density = Vec::with_capacity(N.pow(3) as usize);
    let unit = |i| i as f32 * (2. / (N - 1) as f32) - 1.;
    for k in 0..N {
        for j in 0..N {
            let y = unit(j);
            for i in 0..N {
                let x = unit(i) + 0.12 * (y * 5.2).sin();
                let z = unit(k) + 0.1 * (y * 4.3).cos();
                let r = (x * x + z * z) / (0.50 + 0.24 * y) + y * y;
                let curl = (x * 11. + 2. * (y * 6. - z * 3.).sin()).sin()
                    + (z * 13. - 2. * (x * 5. + y * 4.).cos()).cos()
                    + 0.47 * (x * 19. + y * 21. - z * 15.).sin();
                density.push((150. * (1. - r).max(0.) * (0.95 + 0.49 * curl)) as u8);
            }
        }
    }
    let texture = images.add(Image::new(
        Extent3d {
            width: N,
            height: N,
            depth_or_array_layers: N,
        },
        TextureDimension::D3,
        density,
        TextureFormat::R8Unorm,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    ));
    commands.spawn((
        Steam,
        FogVolume {
            density_texture: Some(texture),
            density_factor: 0.,
            scattering_asymmetry: 0.22,
            absorption: 0.06,
            scattering: 0.72,
            light_intensity: 24.,
            ..default()
        },
        Transform::from_translation(STONES).with_scale(Vec3::splat(0.01)),
    ));
}

fn rise(
    mut walk: ResMut<Walk>,
    time: Res<Time>,
    mut plume: Single<(&mut FogVolume, &mut Transform), With<Steam>>,
) {
    let (volume, transform) = &mut *plume;
    if walk.steam <= 0. {
        if transform.scale.x > 0.01 {
            volume.density_factor = 0.;
            transform.scale = Vec3::splat(0.01);
        }
        return;
    }
    let t = DURATION - walk.steam;
    // The amber lamp is closer to the stones and considerably stronger
    // than the diffuse daylight entering through the window.
    volume.light_intensity = match walk.light {
        crate::walk::Light::Day => 24.,
        crate::walk::Light::Dawn => 16.,
        crate::walk::Light::Sunset => 10.,
        crate::walk::Light::Dusk => 5.,
    };
    let lift = 1. - (-t * 1.35).exp();
    let width = 0.42 + 0.62 * lift + t * 0.42;
    let height = 0.12 + 1.7 * lift;
    transform.translation =
        STONES + Vec3::new(-t * 0.31, height * 0.42 + t * 0.059, 0.05 * (t * 3.).sin());
    transform.scale = Vec3::new(width, height, width.min(1.71));
    transform.rotation = Quat::from_rotation_y(0.93 * t);
    volume.density_factor = 3.4 * (t * 5.).min(1.) * (walk.steam / DURATION).powi(2);
    walk.steam = (walk.steam - time.delta_secs()).max(0.);
}

#[test]
fn stove_can_only_be_used_from_inside_the_steam_room() {
    let mut w = Walk::default();
    for (x, z, ok) in [
        (-7.19, -13.37, true),
        (-7.15, -11.65, false),
        (-9.07, -13.51, false),
    ] {
        w.position = Vec2::new(x, z);
        let direction = STONES - w.camera().translation;
        w.yaw = (-direction.x).atan2(-direction.z);
        w.pitch = direction.y.atan2(direction.xz().length());
        assert_eq!(aimed(&w), ok);
    }
}
