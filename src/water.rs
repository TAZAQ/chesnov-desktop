//! Stream the bank on the way downhill. A low-resolution HDR view mirrors
//! the eye in the lake. Its near plane cuts away everything below the surface.
use crate::{lake::WATER_Y, scene, walk::Walk};
use bevy::{
    asset::io::embedded::EmbeddedAssetRegistry,
    camera::{Hdr, RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    light::{NotShadowCaster, Skybox},
    prelude::*,
    render::render_resource::{AsBindGroup, TextureFormat},
    shader::ShaderRef,
};

// Only the player's camera sees this layer. Never render water into itself.
pub const LAYER: usize = 2;

#[derive(Component)]
pub struct Shore;

#[derive(Component)]
struct Mirror {
    material: Handle<Water>,
    size: UVec2,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct Water {
    #[texture(0)]
    #[sampler(1)]
    reflection: Handle<Image>,
    #[uniform(2)]
    brightness: f32,
}

impl Material for Water {
    fn fragment_shader() -> ShaderRef {
        "embedded://water.wesl".into()
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}

pub fn install(app: &mut App) {
    app.world()
        .resource::<EmbeddedAssetRegistry>()
        .insert_asset(
            "src/water.wesl".into(),
            "water.wesl".as_ref(),
            include_bytes!("water.wesl"),
        );
    app.add_plugins(MaterialPlugin::<Water>::default())
        .add_systems(Update, (stream, reflect).chain().after(scene::daylight));
}

fn resolution(camera: &Camera) -> UVec2 {
    let size = camera
        .physical_viewport_size()
        .unwrap_or(UVec2::new(1280, 800));
    let scale = (1920. / size.max_element().max(1) as f32).min(0.55);
    (size.as_vec2() * scale).round().as_uvec2().max(UVec2::ONE)
}

fn target(size: UVec2) -> Image {
    Image::new_target_texture(size.x, size.y, TextureFormat::Rgba16Float, None)
}

fn stream(
    mut commands: Commands,
    walk: Res<Walk>,
    server: Res<AssetServer>,
    active: Query<Entity, With<Shore>>,
) {
    let z = walk.position.y;
    if let Ok(id) = active.single() {
        if z > -10. {
            commands.entity(id).despawn();
        }
    } else if z <= crate::garden::TRAILHEAD + 2. {
        commands
            .spawn((
                Shore,
                WorldAssetRoot(
                    server.load(
                        GltfAssetLabel::Scene(0).from_asset("embedded://nature/lake-shore.glb"),
                    ),
                ),
            ))
            .observe(scene::prepare_forest)
            .observe(fill);
    }
}

// Don't show the water plane until there is an actual shore to reflect.
fn fill(
    event: On<bevy::world_serialization::WorldInstanceReady>,
    mut commands: Commands,
    camera: Single<(&Camera, &Skybox), With<IsDefaultUiCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Water>>,
) {
    let root = event.entity;
    let (eye, sky) = *camera;
    let size = resolution(eye);
    let reflection = images.add(target(size));
    let water = materials.add(Water {
        reflection: reflection.clone(),
        brightness: sky.brightness,
    });
    commands.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(Plane3d::default().mesh().size(140., 120.))),
        MeshMaterial3d(water.clone()),
        Transform::from_xyz(2., WATER_Y, -104.),
        RenderLayers::layer(LAYER),
        NotShadowCaster,
    ));
    commands.spawn((
        ChildOf(root),
        Mirror {
            material: water,
            size,
        },
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderTarget::from(reflection),
        Hdr,
        bevy::core_pipeline::prepass::DepthPrepass,
        bevy::core_pipeline::prepass::DeferredPrepass,
        Tonemapping::None,
        Msaa::Off,
        sky.clone(),
        DistanceFog::default(),
    ));
}

fn reflected_view(
    eye: Transform,
    lens: PerspectiveProjection,
) -> (Transform, PerspectiveProjection) {
    // Reflect world Y and view Y together to retain right-handed geometry.
    // The second flip is undone while sampling the target in water.wesl.
    let p = eye.translation;
    let q = eye.rotation;
    let view = Transform::from_xyz(p.x, 2. * WATER_Y - p.y, p.z)
        .with_rotation(Quat::from_xyzw(-q.x, q.y, -q.z, q.w));
    let normal = view.rotation.inverse() * Vec3::Y;
    let lens = PerspectiveProjection {
        near_clip_plane: normal.extend(WATER_Y - p.y),
        // Leave a margin for the wave displacement along the screen edges.
        fov: 2. * ((lens.fov * 0.5).tan() * 1.04).atan(),
        ..lens
    };
    (view, lens)
}

#[test]
fn water_plane_separates_shore_and_lakebed() {
    let eye = Transform::from_xyz(2.65, -3.48, -55.);
    for pitch in [-1.4, -0.5, -0.2, 0., 0.35] {
        let eye = eye.with_rotation(Quat::from_euler(EulerRot::YXZ, 0.82, pitch, 0.));
        let (mirror, lens) = reflected_view(eye, PerspectiveProjection::default());
        let forward = eye.forward().as_vec3();
        assert!((mirror.forward().as_vec3() - forward.reflect(Vec3::Y)).length() < 0.00001);
        for dy in [-0.01, 0., 1., 14.] {
            let p = Vec3::new(4.5, WATER_Y + dy, -64.);
            let local = mirror.to_matrix().inverse().transform_point3(p);
            assert!((lens.near_clip_plane.dot(local.extend(1.)) - dy).abs() < 0.0001);
        }
    }
}

type MirrorView<'a> = (
    &'a mut Mirror,
    &'a mut Transform,
    &'a mut Projection,
    &'a mut Skybox,
    &'a mut DistanceFog,
    &'a mut Camera,
);
fn reflect(
    player: Single<
        (&Camera, &Transform, &Projection, &Skybox, &DistanceFog),
        With<IsDefaultUiCamera>,
    >,
    mut mirrors: Query<MirrorView, Without<IsDefaultUiCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Water>>,
) {
    let Ok((mut mirror, mut view, mut lens, mut sky, mut fog, mut camera)) = mirrors.single_mut()
    else {
        return;
    };
    let (main, eye, Projection::Perspective(projection), clouds, haze) = *player else {
        return;
    };
    // Avoid a degenerate clip plane when the whole lake is behind the view.
    camera.is_active = main.is_active && eye.forward().y < (projection.fov * 0.5).sin() + 0.02;
    *sky = clouds.clone();
    *fog = haze.clone();
    if !camera.is_active {
        return;
    }
    let (reflected, clip) = reflected_view(*eye, projection.clone());
    *view = reflected;
    *lens = Projection::Perspective(clip);
    let size = resolution(main);
    if let Some(water) = materials.get(&mirror.material) {
        if size != mirror.size
            && let Some(mut image) = images.get_mut(&water.reflection)
        {
            *image = target(size);
            mirror.size = size;
        }
        if clouds.brightness != water.brightness {
            materials.get_mut(&mirror.material).unwrap().brightness = clouds.brightness;
        }
    }
}
