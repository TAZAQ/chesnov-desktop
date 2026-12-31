//! Keep the bank ready behind the garden. A second HDR view mirrors
//! the eye in the lake. Its near plane cuts away everything below the surface.
use crate::{lake::WATER_Y, scene, walk::Walk};
use bevy::{
    app::SceneSpawnerSystems,
    asset::io::embedded::EmbeddedAssetRegistry,
    camera::{
        CameraProjection, Hdr, RenderTarget,
        primitives::Aabb,
        visibility::{NoCpuCulling, RenderLayers},
    },
    core_pipeline::tonemapping::Tonemapping,
    light::{NotShadowCaster, Skybox},
    pbr::ScreenSpaceReflections,
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, TextureDimension, TextureFormat, TextureUsages,
    },
    shader::ShaderRef,
};

// Only the player's camera sees this layer. Never render water into itself.
pub const LAYER: usize = 2;

// Rounded out from the shoreline in lake-shore.glb, including the two headlands.
const SURFACE: Aabb = Aabb {
    center: Vec3A::new(3., WATER_Y, -104.5),
    half_extents: Vec3A::new(64., 0., 55.5),
};

#[derive(Component)]
pub(crate) struct ShoreProp;

#[derive(Component)]
pub struct Shore {
    warm_frame: u8,
}

impl Shore {
    // Includes two in-flight frames and time for material preparation.
    const WARM_FRAMES: u8 = 12;
    pub fn warming(&self) -> bool {
        (1..=Self::WARM_FRAMES).contains(&self.warm_frame)
    }
}

#[derive(Component)]
struct Mirror {
    material: Handle<Water>,
    size: UVec2,
    hold_seconds: f32,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct Water {
    #[texture(0)]
    #[sampler(1)]
    reflection: Handle<Image>,
    #[uniform(2)]
    sun: Vec4,
    #[texture(3)]
    #[sampler(4)]
    bathymetry: Handle<Image>,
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
        .add_systems(
            Update,
            show_shore
                .after(scene::daylight)
                .before(scene::adapt_display),
        )
        // WorldInstanceReady creates the mirror after Update. Sync its first frame too.
        .add_systems(
            SpawnScene,
            reflect.after(SceneSpawnerSystems::WorldInstanceSpawn),
        );
}

fn resolution(camera: &Camera) -> UVec2 {
    let size = camera
        .physical_viewport_size()
        .unwrap_or(UVec2::new(1280, 800));
    let scale = (3440. / size.max_element().max(1) as f32).min(1.0);
    (size.as_vec2() * scale).round().as_uvec2().max(UVec2::ONE)
}

fn target(size: UVec2) -> Image {
    // The mirror overwrites every pixel before sampling. Skip the CPU copy and upload.
    let mut image = Image::new_uninit(
        Extent3d {
            width: size.x,
            height: size.y,
            ..default()
        },
        TextureDimension::D2,
        TextureFormat::Rgba16Float,
        default(),
    );
    image.texture_descriptor.usage =
        TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
    image
}

#[test]
fn mirror_target_needs_no_cpu_pixels() {
    let size = UVec2::new(1920, 810);
    let image = target(size);
    assert_eq!(image.size(), size);
    assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba16Float);
    assert!(image.data.is_none());
}

pub fn load(commands: &mut Commands, server: &AssetServer) {
    // Register the shore with the rest of the woodland. Keep one instance so a
    // first visit cannot repack mesh buffers or replace the garden's materials.
    commands
        .spawn((
            Shore { warm_frame: 0 },
            Visibility::Hidden,
            WorldAssetRoot(
                server
                    .load(GltfAssetLabel::Scene(0).from_asset("embedded://nature/lake-shore.glb")),
            ),
        ))
        .observe(crate::silhouette::prepare)
        .observe(scene::prepare_forest)
        .observe(fill)
        .observe(scene::forest_loaded);
}

type ShoreStartup<'w> = (
    Option<Res<'w, scene::ForestReady>>,
    Option<Res<'w, scene::Bulb>>,
    Option<Res<'w, crate::pacing::ShaderWarmup>>,
);

fn show_shore(
    mut commands: Commands,
    walk: Res<Walk>,
    (ready, room, startup): ShoreStartup,
    mut shore: Single<(&mut Shore, &mut Visibility)>,
    mut props: Query<&mut Visibility, (With<ShoreProp>, Without<Shore>)>,
    camera: Single<(Entity, Option<&ScreenSpaceReflections>), With<IsDefaultUiCamera>>,
    mut indoor: Local<Option<ScreenSpaceReflections>>,
) {
    // Make both lighting layouts ready even if Space skips the opening.
    // Portal culling is disabled for this short off-screen warmup.
    let (state, visibility) = &mut *shore;
    if startup.is_some()
        && ready.is_some()
        && room.is_some()
        && state.warm_frame <= Shore::WARM_FRAMES
    {
        state.warm_frame += 1;
    }
    let warm = state.warming();
    let z = walk.position.y;
    let visible = warm
        || z <= crate::garden::TRAILHEAD + 2.
        || (z <= -10. && **visibility != Visibility::Hidden);
    visibility.set_if_neq(if visible {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    if visibility.is_changed() {
        for mut prop in &mut props {
            prop.set_if_neq(**visibility);
        }
    }
    if visible {
        if let Some(ssr) = camera.1 {
            *indoor = Some(ssr.clone());
            commands.entity(camera.0).remove::<ScreenSpaceReflections>();
        }
    } else if let Some(settings) = indoor.take() {
        commands.entity(camera.0).insert(settings);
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
    // The generator samples the triangles of the baked shore every 25 cm.
    // 0 is dry, 255 is two metres or deeper. Only the GPU needs a copy.
    let depths = images.add(Image::new(
        Extent3d {
            width: 512,
            height: 444,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        include_bytes!("../assets/lake-depth.bin").to_vec(),
        TextureFormat::R8Unorm,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    ));
    let water = materials.add(Water {
        bathymetry: depths,
        reflection: reflection.clone(),
        sun: (sky.rotation.inverse() * Vec3::Y).extend(sky.brightness),
    });
    commands.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, SURFACE.half_extents.xz()))),
        MeshMaterial3d(water.clone()),
        Transform::from_translation(SURFACE.center.into()),
        RenderLayers::layer(LAYER),
        NotShadowCaster,
    ));
    commands.spawn((
        ChildOf(root),
        Mirror {
            material: water,
            size,
            hold_seconds: 0.,
        },
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderTarget::from(reflection),
        RenderLayers::none(),
        Hdr,
        bevy::core_pipeline::prepass::DepthPrepass,
        bevy::core_pipeline::prepass::DeferredPrepass,
        Tonemapping::None,
        Msaa::Off,
        sky.clone(),
        DistanceFog::default(),
    ));
}

fn sees_water(eye: &Transform, lens: &PerspectiveProjection) -> bool {
    // On the pier the box straddles the eye. Reject a view wholly above the horizon.
    let up = eye.rotation.inverse() * Vec3::Y;
    if -up.z >= (lens.fov * 0.5).tan() * (up.y.abs() + lens.aspect_ratio * up.x.abs()) {
        return false;
    }
    // Bevy updates the camera's Frustum component later, in PostUpdate.
    lens.compute_frustum(&GlobalTransform::from(*eye))
        .intersects_obb_identity(&SURFACE)
}

#[test]
fn mirror_follows_turns_and_keeps_partial_views() {
    use std::f32::consts::PI;
    for aspect_ratio in [1., 1.6, 5120. / 2160.] {
        let lens = PerspectiveProjection {
            fov: 66_f32.to_radians(),
            aspect_ratio,
            ..default()
        };
        let visible = |z, yaw, pitch| {
            let rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.);
            let eye = Transform::from_xyz(2.65, -3.48, z).with_rotation(rotation);
            sees_water(&eye, &lens)
        };
        assert!(!visible(-26., PI, 0.));
        assert!(!visible(-26., 0., -1.4));
        assert!(visible(-47., PI / 2., -0.2));
        assert!(visible(-55., PI, -0.2));
        assert!(visible(-55., 0., -1.4));
        assert!(!visible(-55., 0., 0.8));
        assert!(!visible(-55., PI, 1.4));
    }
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
    Entity,
    Has<NoCpuCulling>,
    &'a mut Mirror,
    &'a mut Transform,
    &'a mut Projection,
    &'a mut Skybox,
    &'a mut DistanceFog,
    &'a mut Camera,
    &'a mut RenderLayers,
);
fn reflect(
    mut commands: Commands,
    player: Single<
        (&Camera, &Transform, &Projection, &Skybox, &DistanceFog),
        With<IsDefaultUiCamera>,
    >,
    shore: Single<(&Visibility, &Shore)>,
    time: Res<Time>,
    mut mirrors: Query<MirrorView, Without<IsDefaultUiCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Water>>,
) {
    let Ok((
        id,
        unculled,
        mut mirror,
        mut view,
        mut lens,
        mut sky,
        mut fog,
        mut camera,
        mut layers,
    )) = mirrors.single_mut()
    else {
        return;
    };
    let (main, eye, Projection::Perspective(projection), clouds, haze) = *player else {
        return;
    };
    let warming = shore.1.warming();
    if warming && !unculled {
        commands.entity(id).insert(NoCpuCulling);
    } else if !warming && unculled {
        commands.entity(id).remove::<NoCpuCulling>();
    }
    // Disabling a view for several frames retires its HDR, depth and deferred
    // attachments. Recreating the full set when the lake comes back into view
    // stalls turns on the switchbacks. Keep an empty view without any lights,
    // geometry or clouds until the water is actually visible.
    camera.is_active = main.is_active;
    let resident = *shore.0 != Visibility::Hidden;
    let visible = resident && (warming || sees_water(eye, projection));
    // Keep the last valid mirror frustum through a short bend in the path.
    // Rebuilding the shadow views twice within one turn can cost a full frame.
    if !resident || warming {
        mirror.hold_seconds = 0.;
    } else if visible {
        mirror.hold_seconds = 2.;
    } else if mirror.hold_seconds > 0. {
        mirror.hold_seconds -= time.delta_secs();
        return;
    }
    if !visible {
        layers.set_if_neq(RenderLayers::none());
        if sky.brightness != 0. {
            sky.brightness = 0.;
        }
        return;
    }
    layers.set_if_neq(RenderLayers::default());
    *sky = clouds.clone();
    *fog = haze.clone();
    let pose = if warming {
        // The reflection looks back at the shore here, including near materials.
        Transform::from_xyz(2.65, -3.48, -55.32).looking_at(Vec3::new(0., -5., -44.), Vec3::Y)
    } else {
        *eye
    };
    let (reflected, clip) = reflected_view(pose, projection.clone());
    view.set_if_neq(reflected);
    *lens = Projection::Perspective(clip);
    let size = resolution(main);
    let Some(mut water) = materials.get_mut(&mirror.material) else {
        return;
    };
    let sun = (clouds.rotation.inverse() * Vec3::Y).extend(clouds.brightness);
    if size == mirror.size && water.sun.abs_diff_eq(sun, 0.00001) {
        return;
    }
    if size != mirror.size {
        let Some(mut image) = images.get_mut(&water.reflection) else {
            return;
        };
        *image = target(size);
        mirror.size = size;
    }
    // A resize replaces the GPU texture view behind the same image handle.
    // Mark the material changed even at constant light so Bevy rebinds it.
    water.sun = sun;
}
