//! Fade the office chair's open mesh into one filtered fabric surface.
//! All three GLB primitives share a pivot, so Bevy's dither masks line up.
use bevy::{
    camera::visibility::{VisibilityRange, VisibilitySystems},
    gltf::GltfMaterialName,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    world_serialization::WorldInstanceReady,
};

#[derive(Component, Clone, Copy)]
enum Weave {
    Threads,
    Cloth,
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        PostUpdate,
        adapt
            .after(TransformSystems::Propagate)
            .before(VisibilitySystems::CheckVisibility),
    );
}

pub(super) fn prepare(
    event: On<WorldInstanceReady>,
    children: Query<&Children>,
    meshes: Query<(&GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
) {
    for entity in children.iter_descendants(event.entity) {
        let Ok((name, mat)) = meshes.get(entity) else {
            continue;
        };
        let layer = match name.0.as_str() {
            "Chair warp" | "Chair weft" => Weave::Threads,
            "Chair weave" => {
                if let Some(mut material) = materials.get_mut(&mat.0)
                    && material.base_color_texture.is_none()
                {
                    material.base_color_texture = Some(images.add(tile()));
                }
                Weave::Cloth
            }
            _ => continue,
        };
        commands.entity(entity).insert((layer, layer.range(1.)));
    }
}

impl Weave {
    // At a pitch of six pixels the threads still read clearly. Finish
    // the fade by four, before the gaps between strands become subpixel.
    fn range(self, pitch_at_one_metre: f32) -> VisibilityRange {
        let fade = pitch_at_one_metre / 6.0..pitch_at_one_metre / 4.0;
        match self {
            Self::Threads => VisibilityRange {
                end_margin: fade,
                ..default()
            },
            Self::Cloth => VisibilityRange {
                start_margin: fade,
                end_margin: f32::MAX..f32::MAX,
                ..default()
            },
        }
    }
}

fn adapt(
    camera: Single<(&Camera, &Projection), With<IsDefaultUiCamera>>,
    mut layers: Query<(&Weave, &GlobalTransform, &mut VisibilityRange)>,
) {
    let (Some(size), Projection::Perspective(lens)) = (camera.0.physical_viewport_size(), camera.1)
    else {
        return;
    };
    let focal = size.y.max(1) as f32 / (2. * (lens.fov * 0.5).tan());
    for (layer, transform, mut range) in &mut layers {
        // The GLB repeats one cell every ~5 mm. Ignore tiny scale changes
        // from rotating the chair so the GPU range buffer can stay cached.
        let pitch = focal * 0.005 * transform.affine().matrix3.y_axis.length();
        range.set_if_neq(layer.range((pitch * 100.).round().max(1.) / 100.));
    }
}

// One crossing in linear light. The weft covers 68% of a cell, the
// darker warp 76%. Average coverage at each mip, down to a single texel.
fn tile() -> Image {
    let mut image = Image::new_uninit(
        Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        default(),
    );
    let mut data = Vec::new();
    let mut cell = [[0_u16; 8]; 8];
    for (row, coverage) in cell.iter_mut().zip([0, 3, 4, 4, 4, 4, 3, 0]) {
        for (texel, warp) in row.iter_mut().zip([12, 85, 85, 85, 85, 85, 85, 12]) {
            *texel = (255 * coverage + warp * (4 - coverage)) / 4;
        }
    }
    for block in [1, 2, 4, 8] {
        for rows in cell.chunks_exact(block) {
            for x in (0..8).step_by(block) {
                let sum: u16 = rows.iter().flat_map(|row| &row[x..x + block]).sum();
                let c = (sum / (block * block) as u16) as u8;
                data.extend_from_slice(&[c, c, c, 255]);
            }
        }
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = 4;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

#[test]
fn distant_weave_preserves_brightness_without_stripes() {
    let image = tile();
    assert_eq!(image.texture_descriptor.mip_level_count, 4);
    let bytes = image.data.unwrap();
    let mut mips = bytes.as_slice();
    let mut mean = 0.;
    for side in [8, 4, 2, 1] {
        let (level, rest) = mips.split_at(side * side * 4);
        mips = rest;
        let pixels = level.iter().step_by(4).copied();
        let avg = pixels.clone().map(f32::from).sum::<f32>() / (side * side) as f32;
        if side == 8 {
            assert_ne!(pixels.clone().max(), pixels.clone().min());
            mean = avg;
        }
        assert!((avg - mean).abs() < 1.);
        if side <= 2 {
            assert_eq!(pixels.clone().max(), pixels.min());
        }
    }
    assert!(mips.is_empty());
}
