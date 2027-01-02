//! The lake is visible from the house. Mirror the eye in the surface and clip
//! the lake bed from the reflection, keeping the complete shoreline resident.
use crate::{
    lake::WATER_Y,
    scene,
    walk::{Light, Walk},
};
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    app::SceneSpawnerSystems,
    asset::io::embedded::EmbeddedAssetRegistry,
    camera::{
        CameraProjection, Hdr, RenderTarget,
        primitives::Aabb,
        visibility::{NoCpuCulling, RenderLayers, VisibilitySystems, VisibleEntities},
    },
    core_pipeline::tonemapping::Tonemapping,
    light::{NotShadowCaster, Skybox},
    mesh::MeshVertexBufferLayoutRef,
    pbr::{
        ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline,
        MaterialPipeline, MaterialPipelineKey, MeshPipelineKey, ScreenSpaceReflections,
    },
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError,
        TextureDimension, TextureFormat, TextureUsages,
    },
    shader::ShaderRef,
};
use std::any::TypeId;

// Only the player's camera sees this layer. Never render water into itself.
pub const LAYER: usize = 2;

// The 512 × 444 depth texels span 25 cm each, starting at (-66.15, -17.63).
const SURFACE: Aabb = Aabb {
    center: Vec3A::new(-66.15 + 64., WATER_Y, -17.63 - 55.5),
    half_extents: Vec3A::new(64., 0., 55.5),
};

#[derive(Component)]
pub struct Shore {
    warm_frame: u8,
    ripples: f32,
}

impl Shore {
    // Includes two in-flight frames and time for material preparation.
    const WARM_FRAMES: u8 = 12;
    pub fn warming(&self) -> bool {
        (1..=Self::WARM_FRAMES).contains(&self.warm_frame)
    }

    fn breeze(&mut self, wind: bool, dt: f32) {
        // Change wave height over 400 ms without restarting the waves' clock.
        let rate = if wind { 2.5 } else { -2.5 };
        self.ripples = (self.ripples + rate * dt).clamp(0., 1.);
    }
}

#[derive(Component, Default)]
struct Mirror {
    material: Handle<Water>,
    size: UVec2,
    full_resolution: bool,
    linger: f32,
}

impl Mirror {
    // Dropping the render view between short turns forces Bevy to rebuild its
    // draw lists when water re-enters the frame. Keep rendering through the turn.
    fn track(&mut self, visible: bool, dt: f32) -> bool {
        self.linger = if visible {
            0.35
        } else {
            (self.linger - dt).max(0.)
        };
        self.linger > 0.
    }
}

#[test]
fn mirror_survives_a_glance_away_but_sleeps_when_facing_inland() {
    let mut mirror = Mirror::default();
    assert!(!mirror.track(false, 0.));
    for hz in [30., 60., 120.] {
        assert!(mirror.track(true, 1.));
        for _ in 0..(hz * 0.3) as usize {
            assert!(mirror.track(false, 1. / hz));
        }
        assert!(mirror.track(true, 0.));
        assert!(mirror.track(false, 0.25));
        assert!(!mirror.track(false, 0.15));
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct Water {
    #[texture(0)]
    #[sampler(1)]
    reflection: Handle<Image>,
    #[uniform(2)]
    weather: Vec2,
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
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.fragment.as_mut().unwrap().entry_point = Some("fragment".into());
        // Blend over the lit bed, but keep the depth of the water surface.
        // Otherwise underwater sand decals can draw on top of reflections.
        if let Some(depth) = &mut descriptor.depth_stencil {
            depth.depth_write_enabled = Some(true);
        }
        Ok(())
    }
}

// Bevy skips SSAO on transparent surfaces. The sand blend sits just 1.5 mm
// above the same terrain, so it can share the depth pass's occlusion. Without
// it the opaque sand has a bright outline wherever it falls in shadow.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct SandBlend {}

pub type SandFringe = ExtendedMaterial<StandardMaterial, SandBlend>;

impl MaterialExtension for SandBlend {
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key
            .mesh_key
            .contains(MeshPipelineKey::SCREEN_SPACE_AMBIENT_OCCLUSION)
            && let Some(fragment) = &mut descriptor.fragment
        {
            fragment
                .shader_defs
                .push("SCREEN_SPACE_AMBIENT_OCCLUSION".into());
        }
        Ok(())
    }
}

// One transparent pass over both the trees and their reflection. The depth
// buffer still hides it behind the headlands, foreground and nearby water.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct BankMist {
    #[uniform(5)]
    water_y: f32,
}

impl Material for BankMist {
    fn fragment_shader() -> ShaderRef {
        Water::fragment_shader()
    }

    fn enable_shadows() -> bool {
        false
    }

    fn enable_prepass() -> bool {
        false
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.fragment.as_mut().unwrap().entry_point = Some("bank_mist".into());
        Ok(())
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
    app.add_plugins((
        MaterialPlugin::<Water>::default(),
        MaterialPlugin::<BankMist>::default(),
        MaterialPlugin::<SandFringe>::default(),
    ))
    .add_systems(
        Update,
        prepare_shore
            .after(scene::daylight)
            .before(scene::adapt_display),
    )
    // WorldInstanceReady creates the mirror after Update. Sync its first frame too.
    .add_systems(
        SpawnScene,
        reflect.after(SceneSpawnerSystems::WorldInstanceSpawn),
    )
    .add_systems(
        PostUpdate,
        clip_to_water.after(VisibilitySystems::CheckVisibility),
    );
}

fn resolution(camera: &Camera, full: bool) -> UVec2 {
    let size = camera
        .physical_viewport_size()
        .unwrap_or(UVec2::new(1280, 800));
    let scale = (3440. / size.max_element().max(1) as f32).min(1.) * if full { 1. } else { 0.5 };
    (size.as_vec2() * scale).round().as_uvec2().max(UVec2::ONE)
}

#[test]
fn mirror_scales_both_dimensions_without_resizing_the_main_view() {
    for (size, half) in [
        ((3440, 1440), (1720, 720)),
        ((1920, 1080), (960, 540)),
        ((5120, 2160), (1720, 726)),
        ((1440, 3440), (720, 1720)),
        ((1279, 799), (640, 400)),
        ((0, 0), (1, 1)),
    ] {
        let camera = Camera {
            viewport: Some(bevy::camera::Viewport {
                physical_size: size.into(),
                ..default()
            }),
            ..default()
        };
        assert_eq!(resolution(&camera, false), UVec2::from(half));
        if size == (3440, 1440) {
            assert_eq!(resolution(&camera, true), UVec2::from(size));
        }
    }
}

#[test]
fn reversing_the_wind_during_a_transition_resumes_from_the_current_height() {
    let mut shore = Shore {
        warm_frame: 0,
        ripples: 1.,
    };
    shore.breeze(false, 0.2);
    assert_eq!(shore.ripples, 0.5);
    shore.breeze(true, 0.1);
    assert_eq!(shore.ripples, 0.75);
    shore.breeze(false, 1.);
    assert_eq!(shore.ripples, 0.);
    shore.breeze(true, 1.);
    assert_eq!(shore.ripples, 1.);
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
            Shore {
                warm_frame: 0,
                ripples: 1.,
            },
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

type ShoreStartup<'w, 's> = (
    Option<Res<'w, scene::ForestReady>>,
    Option<Res<'w, scene::Bulb>>,
    Option<Res<'w, crate::pacing::ShaderWarmup>>,
    Option<Single<'w, 's, &'static mut Visibility, With<MeshMaterial3d<BankMist>>>>,
);

fn prepare_shore(
    mut commands: Commands,
    walk: Res<Walk>,
    time: Res<Time>,
    (ready, room, startup, mist): ShoreStartup,
    mut shore: Single<&mut Shore>,
    camera: Single<(Entity, Option<&ScreenSpaceReflections>), With<IsDefaultUiCamera>>,
    mut indoor: Local<Option<ScreenSpaceReflections>>,
) {
    // Make both lighting layouts ready even if Space skips the opening.
    // Portal culling is disabled for this short off-screen warmup.
    shore.breeze(walk.wind, time.delta_secs());
    if startup.is_some()
        && ready.is_some()
        && room.is_some()
        && shore.warm_frame <= Shore::WARM_FRAMES
    {
        shore.warm_frame += 1;
    }
    if shore.warming() || !walk.indoors() {
        if let Some(ssr) = camera.1 {
            *indoor = Some(ssr.clone());
            commands.entity(camera.0).remove::<ScreenSpaceReflections>();
        }
    } else if let Some(settings) = indoor.take() {
        commands.entity(camera.0).insert(settings);
    }
    if let Some(mut mist) = mist {
        mist.set_if_neq(
            if shore.warming() || matches!(walk.light, Light::Dawn | Light::Dusk) {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        );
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
    mut mist: ResMut<Assets<BankMist>>,
) {
    let root = event.entity;
    let (eye, sky) = *camera;
    #[cfg(test)]
    let full_resolution = std::env::var("CHESNOV_FULL_REFLECTION").as_deref() == Ok("1");
    #[cfg(not(test))]
    let full_resolution = false;
    let size = resolution(eye, full_resolution);
    let reflection = images.add(target(size));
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
        weather: Vec2::new(sky.brightness, 1.),
    });
    commands.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(Plane3d::new(Vec3::Y, SURFACE.half_extents.xz()))),
        MeshMaterial3d(water.clone()),
        Transform::from_translation(SURFACE.center.into()),
        RenderLayers::layer(LAYER),
        NotShadowCaster,
    ));
    // This cross section bounds the rays entering the distant basin. Its
    // centre is closer to the player than the water mesh in the alpha sort.
    commands.spawn((
        ChildOf(root),
        Mesh3d(meshes.add(Rectangle::new(132., 13.))),
        MeshMaterial3d(mist.add(BankMist { water_y: WATER_Y })),
        Transform::from_xyz(SURFACE.center.x, WATER_Y + 6.5, -46.),
        RenderLayers::layer(LAYER),
        NotShadowCaster,
        Visibility::Hidden,
    ));
    commands.spawn((
        ChildOf(root),
        Mirror {
            material: water,
            size,
            full_resolution,
            linger: 0.,
        },
        Camera3d::default(),
        Camera {
            order: -1,
            ..default()
        },
        RenderTarget::from(reflection),
        Hdr,
        TemporalAntiAliasing::default(),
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
    for aspect_ratio in [1., 1.6, 3440. / 1440.] {
        let lens = PerspectiveProjection {
            fov: 66_f32.to_radians(),
            aspect_ratio,
            ..default()
        };
        let visible = |z, yaw, pitch| {
            let rotation = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.);
            let eye = Transform::from_xyz(-2.5, -3.55, z).with_rotation(rotation);
            sees_water(&eye, &lens)
        };
        assert!(visible(3., 0., -0.1));
        assert!(!visible(-4., PI, 0.));
        assert!(!visible(-4., 0., -1.4));
        assert!(visible(-16., PI / 2., -0.2));
        assert!(visible(-23., PI, -0.2));
        assert!(visible(-23., 0., -1.4));
        assert!(!visible(-23., 0., 0.8));
        assert!(!visible(-23., PI, 1.4));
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

// From the reflected eye, rays through the lake lie on or below the plane
// joining the eye to the near edge of the water rectangle. Reject only meshes
// wholly on the house side, including the angular margin for distorted rays.
struct BankPlane {
    eye: Vec3A,
    normal: Vec3A,
    spread: f32,
}

impl BankPlane {
    fn new(eye: Vec3A, lens: &PerspectiveProjection, height: u32) -> Self {
        let edge = SURFACE.center.z + SURFACE.half_extents.z;
        let normal = Vec3A::new(0., eye.z - edge, WATER_Y - eye.y).normalize();
        // The two unfiltered slope components in water.wesl are bounded by
        // 1.21 * (1.72, 2.06). Rotation preserves their norm (<3.25), hence
        // at most (.006,.015) in UV. Add inset, filtering and rounding pixels.
        // Multiplying by the lens spans bounds the sine of the angular change
        // at every yaw and pitch, including the corners of a wide viewport.
        let aspect = lens.aspect_ratio;
        let margin = 0.006 * aspect + 0.015 + (2. + aspect) / height.max(1) as f32;
        let spread = 2. * (lens.fov * 0.5).tan() * margin;
        Self {
            eye,
            normal,
            spread,
        }
    }

    fn visible(&self, center: Vec3A, half: Vec3A) -> bool {
        let delta = center - self.eye;
        let extent = half + Vec3A::splat(0.17); // Include bending crowns.
        let nearest = self.normal.dot(delta) - self.normal.abs().dot(extent);
        nearest <= 0. || nearest <= self.spread * (delta.abs() + extent).length()
    }
}

type MirrorDraws<'a> = (
    &'a Camera,
    &'a GlobalTransform,
    &'a Projection,
    &'a mut VisibleEntities,
    &'a Mirror,
    Has<NoCpuCulling>,
);

fn clip_to_water(mirror: Option<Single<MirrorDraws>>, meshes: Query<(&GlobalTransform, &Aabb)>) {
    let Some(mut mirror) = mirror else { return };
    let (camera, transform, projection, draws, target, warming) = &mut *mirror;
    let eye = transform.translation_vec3a();
    if *warming
        || !camera.is_active
        || eye.z < crate::walk::DECK
        || camera.physical_viewport_size() != Some(target.size)
    {
        return;
    }
    let Projection::Perspective(lens) = *projection else {
        return;
    };
    let plane = BankPlane::new(eye, lens, target.size.y);
    draws.get_mut(TypeId::of::<Mesh3d>()).retain(|&entity| {
        let Ok((world, bounds)) = meshes.get(entity) else {
            return true;
        };
        let m = world.affine();
        plane.visible(
            m.transform_point3a(bounds.center),
            m.matrix3.abs() * bounds.half_extents,
        )
    });
}

#[test]
fn mirror_keeps_the_near_edge_at_oblique_angles() {
    let size = UVec2::new(1720, 720);
    for aspect_ratio in [0.75, size.x as f32 / size.y as f32, 3.5] {
        let lens = PerspectiveProjection {
            fov: 69_f32.to_radians(),
            aspect_ratio,
            ..default()
        };
        for eye in [Vec3A::new(-4., -12.35, -6.), Vec3A::new(4., -12.35, 7.)] {
            let plane = BankPlane::new(eye, &lens, size.y);
            assert!(!plane.visible(Vec3A::ZERO, Vec3A::splat(1.)));
            assert!(plane.visible(Vec3A::new(0., -5., -15.), Vec3A::splat(4.)));
            let span = 2. * (lens.fov * 0.5).tan();
            for x in [-66.15, -2.5, 61.85] {
                let edge = Vec3A::new(x, WATER_Y, -17.63) - eye;
                for yaw in [-1.4, 0., 1.4] {
                    for pitch in [-0.4, 0., 0.9] {
                        let q = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.);
                        let depth = (q.inverse() * edge).z.abs();
                        // Include a half-texel filter at maximum ripple offset.
                        for u in [-0.006, 0.006] {
                            let shift = q * Vec3A::new(u * aspect_ratio, 0.017, 0.) * span * depth;
                            let beyond = eye + (edge + shift) * 1.25;
                            assert!(plane.visible(beyond, Vec3A::ZERO));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn water_plane_separates_shore_and_lakebed() {
    let eye = Transform::from_xyz(-2.5, -3.55, -23.);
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
    &'a mut TemporalAntiAliasing,
);
fn reflect(
    mut commands: Commands,
    player: Single<
        (&Camera, &Transform, &Projection, &Skybox, &DistanceFog),
        With<IsDefaultUiCamera>,
    >,
    shore: Single<&Shore>,
    time: Res<Time>,
    mut mirrors: Query<MirrorView, Without<IsDefaultUiCamera>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<Water>>,
) {
    let Ok((id, unculled, mut mirror, mut view, mut lens, mut sky, mut fog, mut camera, mut taa)) =
        mirrors.single_mut()
    else {
        return;
    };
    let (main, eye, Projection::Perspective(projection), clouds, haze) = *player else {
        return;
    };
    let warming = shore.warming();
    if warming && !unculled {
        commands.entity(id).insert(NoCpuCulling);
    } else if !warming && unculled {
        commands.entity(id).remove::<NoCpuCulling>();
    }
    // Motion vectors on the mirrored trees stabilize their fine silhouettes.
    // The main view only has the depth and motion of the lake bed here.
    let reset_history =
        !camera.is_active || (unculled && !warming) || sky.brightness != clouds.brightness;
    camera.is_active =
        main.is_active && (warming || mirror.track(sees_water(eye, projection), time.delta_secs()));
    *sky = clouds.clone();
    *fog = haze.clone();
    if !camera.is_active {
        return;
    }
    let pose = if warming {
        // The reflection looks back at the shore here, including near materials.
        Transform::from_xyz(-2.5, -3.55, -23.9).looking_at(Vec3::new(0., 0., -4.), Vec3::Y)
    } else {
        *eye
    };
    let (reflected, clip) = reflected_view(pose, projection.clone());
    view.set_if_neq(reflected);
    *lens = Projection::Perspective(clip);
    let size = resolution(main, mirror.full_resolution);
    if reset_history || size != mirror.size {
        taa.reset = true;
    }
    let Some(mut water) = materials.get_mut(&mirror.material) else {
        return;
    };
    let weather = Vec2::new(clouds.brightness, shore.ripples);
    if size == mirror.size && water.weather == weather {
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
    water.weather = weather;
}
