//! A fixed floor stand shared by movement, picking, and the ball simulation.
use super::{Body, Walk};
use bevy::prelude::*;

pub(crate) const BASE: (Body, Transform) = (
    Body {
        round: true,
        ..Body::fixed([0.316, 0.48, 0.316])
    },
    Transform::from_xyz(-1.97, 0., -1.39),
);

pub(super) fn in_sight(walk: &Walk) -> bool {
    if !walk.indoors() || walk.opening.is_some() || walk.inspecting || walk.focus > 0. {
        return false;
    }
    let camera = walk.camera();
    let delta = BASE.1.translation + Vec3::Y * 0.35 - camera.translation;
    delta.length() < 2.45 && camera.forward().dot(delta.normalize()) > 0.971
}

pub(super) fn spawn(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut finish = |hex: u32, metallic, perceptual_roughness| {
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8),
            metallic,
            perceptual_roughness,
            ..default()
        }))
    };
    let black = finish(0x28272a, 0.48, 0.41);
    let wood = finish(0x905837, 0., 0.48);
    let brass = finish(0xd39b53, 0.77, 0.29);
    let disc = Mesh3d(meshes.add(Cylinder::new(1., 1.)));
    let hoop = Mesh3d(meshes.add(Torus {
        major_radius: 0.099,
        minor_radius: 0.009,
    }));
    commands
        .spawn((
            Name::new("Basketball stand"),
            BASE.0,
            BASE.1,
            Visibility::Inherited,
        ))
        .with_children(|parts| {
            for (height, radius, depth, finish) in [
                (0.009, 0.146, 0.018, &black),
                (0.02, 0.155, 0.004, &brass),
                (0.035, 0.158, 0.026, &wood),
                (0.05, 0.151, 0.004, &black),
            ] {
                parts.spawn((
                    disc.clone(),
                    finish.clone(),
                    Transform::from_xyz(0., height, 0.)
                        .with_scale(Vec3::new(radius, depth, radius)),
                ));
            }
            // Three flared legs with brass ferrules, supporting an open ring.
            for i in 0..3 {
                let outward =
                    Quat::from_rotation_y(0.23 + i as f32 * std::f32::consts::TAU / 3.) * Vec3::Z;
                let axis = Vec3::Y * 0.461 - outward * 0.037;
                let foot = outward * 0.136 + Vec3::Y * 0.048;
                for (u, radius, length, finish) in [
                    (0.5, 0.011, axis.length(), &black),
                    (0.034, 0.013, 0.031, &brass),
                    (0.959, 0.012, 0.021, &brass),
                ] {
                    parts.spawn((
                        disc.clone(),
                        finish.clone(),
                        Transform::from_translation(foot + axis * u)
                            .with_rotation(Quat::from_rotation_arc(Vec3::Y, axis.normalize()))
                            .with_scale(Vec3::new(radius, length, radius)),
                    ));
                }
            }
            parts.spawn((hoop.clone(), brass, Transform::from_xyz(0., 0.499, 0.)));
            parts.spawn((hoop, black, Transform::from_xyz(0., 0.517, 0.)));
        });
}
