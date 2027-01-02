use crate::breeze;
use crate::walk::{Light, Sandals as SandalLocation, Walk};
use bevy::{
    anti_alias::taa::TemporalAntiAliasing,
    asset::io::embedded::EmbeddedAssetRegistry,
    camera::Hdr,
    core_pipeline::tonemapping::Tonemapping,
    gltf::GltfMaterialName,
    light::{
        CascadeShadowConfig, EnvironmentMapLight, FogVolume, GeneratedEnvironmentMapLight,
        NotShadowCaster, ShadowFilteringMethod, Skybox, VolumetricFog, VolumetricLight,
    },
    pbr::{
        ContactShadows, DefaultOpaqueRendererMethod, ScreenSpaceAmbientOcclusion,
        ScreenSpaceAmbientOcclusionQualityLevel, ScreenSpaceReflections,
    },
    post_process::bloom::Bloom,
    prelude::*,
    render::render_resource::{
        Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
    },
    render::view::ColorGrading,
    world_serialization::WorldInstanceReady,
};

#[derive(Resource, Default)]
pub struct Bulb {
    desk: Handle<StandardMaterial>,
    covers: Vec<(Handle<StandardMaterial>, LinearRgba)>,
}

#[derive(Resource)]
pub struct Skies {
    day: Handle<Image>,
    sunset: Handle<Image>,
    dusk: Handle<Image>,
}

// SkyboxPlugin provides a filtered cube sampler. The other five faces are
// unused. Keep this small, render-only image separate from the room's HDR probes.
fn cloud_map() -> Image {
    let field = image::load_from_memory(include_bytes!("../assets/clouds.png"))
        .expect("baked sky field")
        .into_rgba8();
    let (width, height) = field.dimensions();
    let mut pixels = field.into_raw();
    pixels.resize(pixels.len() * 6, 0);
    let mut image = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8Unorm,
        bevy::asset::RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

#[derive(Component)]
pub struct Fixture(f32);

const DAY_SKY: f32 = 1930.;
const DAY_REFLECTIONS: f32 = 3020.;
const SUNLIGHT: f32 = 12100.;
const DAY_HAZE: Color = Color::srgba(0.36, 0.46, 0.45, 0.32);
// The lake is towards -Z. Keep the sun behind the cottage, rising on the
// bathhouse side and setting on the kitchen side. The sky has no solar disk.
const DAWN_POSITION: Vec3 = Vec3::new(5.14, 1.26, 1.62);
const DAY_POSITION: Vec3 = Vec3::new(-5.65, 7.8, 1.98);
const SUNSET_POSITION: Vec3 = Vec3::new(-4.9, 1.65, 1.8);

fn sunset(mut cube: Image) -> Image {
    for pixel in cube.data.as_mut().unwrap().as_chunks_mut::<4>().0 {
        let v = u32::from_le_bytes(*pixel);
        let r = v & 511;
        let g = ((v >> 9) & 511) * 83 / 100;
        let b = ((v >> 18) & 511) * 69 / 100;
        *pixel = ((v & !0x7ffffff) | (b << 18) | (g << 9) | r).to_le_bytes();
    }
    cube
}

// Bevy filters generated environment maps every frame. This room has one static
// probe per lighting preset. Reuse its output until the source or GPU target changes.
pub fn cache_reflections(app: &mut App) {
    use bevy::{
        pbr::{
            MeshPipelineKey, ViewKeyCache,
            deferred::DeferredLightingLayout,
            generate::{
                GeneratorBindGroups, GeneratorPipelines, RenderEnvironmentMap, filtering_system,
                prepare_generated_environment_map_intermediate_textures,
            },
        },
        render::{
            Render, RenderApp, RenderSystems,
            render_resource::{PipelineCache, SpecializedRenderPipelines, TextureId},
        },
    };

    #[derive(Component)]
    struct Baked(TextureId, TextureId);

    // The opening briefly draws the lake with SSR disabled. Prepare the other
    // lighting variant even if that is the first frame with the full scene.
    // Only the main camera uses SSAO. The mirror never needs SSR.
    fn warm_lake(
        views: Res<ViewKeyCache>,
        cache: Res<PipelineCache>,
        layout: Res<DeferredLightingLayout>,
        mut pipelines: ResMut<SpecializedRenderPipelines<DeferredLightingLayout>>,
    ) {
        let ssr = MeshPipelineKey::SCREEN_SPACE_REFLECTIONS;
        for &key in views.values() {
            if key.contains(MeshPipelineKey::SCREEN_SPACE_AMBIENT_OCCLUSION) || key.contains(ssr) {
                pipelines.specialize(&cache, &layout, key ^ ssr);
            }
        }
    }

    fn reuse(mut commands: Commands, maps: Query<(Entity, &RenderEnvironmentMap, &Baked)>) {
        for (entity, map, baked) in &maps {
            if (baked.0, baked.1)
                == (
                    map.environment_map.texture.id(),
                    map.specular_map.texture.id(),
                )
            {
                commands.entity(entity).remove::<RenderEnvironmentMap>();
            }
        }
    }

    fn remember(
        mut commands: Commands,
        cache: Res<PipelineCache>,
        pipelines: Option<Res<GeneratorPipelines>>,
        maps: Query<(Entity, &RenderEnvironmentMap), With<GeneratorBindGroups>>,
    ) {
        let Some(p) = pipelines else { return };
        if [
            p.downsample_first,
            p.downsample_second,
            p.copy,
            p.radiance,
            p.irradiance,
        ]
        .iter()
        .all(|id| cache.get_compute_pipeline(*id).is_some())
        {
            for (entity, map) in &maps {
                commands.entity(entity).insert(Baked(
                    map.environment_map.texture.id(),
                    map.specular_map.texture.id(),
                ));
            }
        }
    }
    // Both cameras use Bevy 0.20's Skybox pass. Register its shader before RenderStartup.
    app.world()
        .resource::<EmbeddedAssetRegistry>()
        .insert_asset(
            "src/clouds.wesl".into(),
            "bevy_core_pipeline/skybox/skybox.wesl".as_ref(),
            include_bytes!("clouds.wesl"),
        );
    app.insert_resource(DefaultOpaqueRendererMethod::deferred());
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        (
            warm_lake.in_set(RenderSystems::Prepare),
            reuse
                .after(RenderSystems::ExtractCommands)
                .before(prepare_generated_environment_map_intermediate_textures),
            remember.after(filtering_system),
        ),
    );
}

pub fn furnish(
    mut commands: Commands,
    registry: Res<EmbeddedAssetRegistry>,
    mut images: ResMut<Assets<Image>>,
    walk: Res<Walk>,
) {
    registry.insert_asset(
        "assets/desktop.png".into(),
        "desktop.png".as_ref(),
        asset_bytes!("desktop.png"),
    );
    // Six contiguous 1024px faces in WebGPU order (+X, -X, +Y, -Y, +Z, -Z).
    let mut cube = Image::new(
        Extent3d {
            width: 1024,
            height: 1024,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        asset_bytes!("creekwood.rgb9e5").to_vec(),
        TextureFormat::Rgb9e5Ufloat,
        default(),
    );
    cube.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    let sky = images.add(cube.clone());
    let warm = images.add(sunset(cube.clone()));
    // Cool the red and green mantissas in RGB9E5, preserving blue and the shared exponent.
    for pixel in cube.data.as_mut().unwrap().as_chunks_mut::<4>().0 {
        let value = u32::from_le_bytes(*pixel);
        let red = (value & 511) * 32 / 100;
        let green = ((value >> 9) & 511) * 57 / 100;
        *pixel = ((value & !0x3ffff) | (green << 9) | red).to_le_bytes();
    }
    commands.insert_resource(Skies {
        day: sky.clone(),
        sunset: warm,
        dusk: images.add(cube),
    });
    commands.spawn((
        Camera3d::default(),
        IsDefaultUiCamera,
        bevy::camera::visibility::RenderLayers::default().with(crate::water::LAYER),
        Hdr,
        Msaa::Off,
        Projection::Perspective(PerspectiveProjection {
            fov: 66.0_f32.to_radians(),
            ..default()
        }),
        walk.camera(),
        DistanceFog {
            color: DAY_HAZE,
            falloff: FogFalloff::Linear {
                start: 6.5,
                end: 38.,
            },
            ..default()
        },
        (
            TemporalAntiAliasing::default(),
            bevy::anti_alias::contrast_adaptive_sharpening::ContrastAdaptiveSharpening::default(),
            ShadowFilteringMethod::Temporal,
            ScreenSpaceAmbientOcclusion {
                quality_level: ScreenSpaceAmbientOcclusionQualityLevel::Ultra,
                radius: 0.56,
                ..default()
            },
            ScreenSpaceReflections {
                linear_steps: 28,
                thickness: 0.13,
                edge_fadeout: 0.02..0.14,
                ..default()
            },
            VolumetricFog {
                ambient_intensity: 0.0,
                step_count: 40,
                jitter: 0.7,
                ..default()
            },
            ContactShadows::default(),
            Tonemapping::AcesFitted,
        ),
        Bloom {
            intensity: 0.085,
            ..default()
        },
        Skybox {
            image: Some(images.add(cloud_map())),
            brightness: DAY_SKY,
            ..default()
        },
        GeneratedEnvironmentMapLight {
            environment_map: sky,
            intensity: DAY_REFLECTIONS,
            ..default()
        },
    ));

    commands.spawn((
        FogVolume {
            density_factor: 0.022,
            scattering_asymmetry: 0.39,
            absorption: 0.08,
            light_tint: Color::srgb(1., 0.88, 0.74),
            ..default()
        },
        Transform::from_xyz(0., 1.75, 3.35).with_scale(Vec3::new(9., 3.5, 10.7)),
    ));
    // The local light covers a four-metre sitting area. Limit its six
    // cube faces independently of the large outdoor cascade maps.
    commands.insert_resource(bevy::light::PointLightShadowMap { size: 768 });
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(1., 0.945, 0.872),
        brightness: 765.,
        ..default()
    });
    commands.spawn((
        VolumetricLight,
        crate::silhouette::lights(),
        DirectionalLight {
            color: Color::srgb(1.0, 0.953, 0.91),
            illuminance: SUNLIGHT,
            shadow_maps_enabled: true,
            contact_shadows_enabled: true,
            soft_shadow_size: Some(0.055),
            ..default()
        },
        CascadeShadowConfig {
            bounds: vec![4.2, 10.5, 58.],
            minimum_distance: 0.1,
            overlap_proportion: 0.32,
        },
        Transform::from_translation(DAY_POSITION).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    // Keep wall lights local. The trim already glows in the material.
    for (x, y, z, lumens, range) in [
        (-14.94, -0.10, -4.21, 3500., 4.),
        (8.05, 2.26, -3.65, 1850., 2.85),
        (10.68, 2.25, -3.55, 1650., 2.55),
        (10.92, 1.9, -1.88, 1230., 2.74),
        (-3.96, 1.44, 5.67, 3380., 4.51),
        (4.31, 2.52, 7.26, 2650., 2.24),
        (3.42, 2.67, 3.78, 2130., 2.91),
        (0., 2.54, 6.53, 1560., 3.71),
        (2.22, 2.54, 7.63, 1240., 2.64),
    ] {
        commands.spawn((
            Fixture(lumens),
            crate::silhouette::lights(),
            PointLight {
                color: Color::srgb(1., 0.74, 0.47),
                intensity: 0.,
                radius: 0.18,
                range,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::from_xyz(x, y, z),
        ));
    }
}

pub fn attach_lights(commands: &mut Commands, owner: Entity, id: &str) {
    // All offsets are in the fixture's own frame, in metres.
    let fill = match id {
        "pendant" => Some((0., 0.435, 0., 8900., 4.3)),
        "lantern-beach" => Some((0., 0.26, 0., 1950., 4.2)),
        "lantern-5" => Some((0., 0.061, 0., 7730., 5.46)),
        "lantern-4" => Some((0., 0.33, 0., 1450., 2.65)),
        "lantern-2" | "lantern-3" => Some((0., 0.176, 0., 264., 1.41)),
        name if name.starts_with("lantern-") => Some((0., 0.33, 0., 724., 1.94)),
        "barbecue" => Some((3.17, 0.815, -0.263, 853., 2.11)),
        _ => None,
    };
    if let Some((x, y, z, lumens, range)) = fill {
        commands.spawn((
            ChildOf(owner),
            Fixture(lumens),
            crate::silhouette::lights(),
            PointLight {
                color: Color::srgb(1., 0.74, 0.47),
                intensity: 0.,
                radius: 0.18,
                range,
                ..default()
            },
            Transform::from_xyz(x, y, z),
        ));
    }
    if id != "lamp" {
        return;
    }
    // A little spill inside the shade makes the switch visible at eye level.
    commands.spawn((
        ChildOf(owner),
        PointLight {
            color: Color::srgb(1., 0.72, 0.4),
            intensity: 0.,
            radius: 0.055,
            range: 0.68,
            ..default()
        },
        Transform::from_xyz(0., 0.570, -0.238),
    ));
    commands.spawn((
        ChildOf(owner),
        crate::silhouette::lights(),
        SpotLight {
            color: Color::srgb(1., 0.78, 0.49),
            intensity: 0.,
            inner_angle: 0.41,
            outer_angle: 0.89,
            range: 2.45,
            radius: 0.075,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(0., 0.567, -0.232)
            .looking_at(Vec3::new(-0.12, -0.018, -0.537), Vec3::NEG_X),
    ));
}

pub fn adapt_display(
    camera: Single<&Camera, With<IsDefaultUiCamera>>,
    mut ui: ResMut<UiScale>,
    mut ao: Single<&mut ScreenSpaceAmbientOcclusion>,
    ssr: Option<Single<&mut ScreenSpaceReflections>>,
    mut fog: Single<&mut VolumetricFog>,
    mut contact: Single<&mut ContactShadows>,
) {
    let (Some(physical), Some(logical)) = (
        camera.physical_viewport_size(),
        camera.logical_viewport_size(),
    ) else {
        return;
    };
    // Logical pixels already account for Windows scaling.
    let scale = (logical.y / 1000.).min(logical.x / 1180.).clamp(1., 2.25);
    if ui.0 != scale {
        ui.0 = scale;
    }
    // At higher pixel densities fewer samples per pixel are needed.
    use ScreenSpaceAmbientOcclusionQualityLevel::*;
    let (quality, steps, rays, shadow_steps) = match physical.x * physical.y {
        9_500_000.. => (Medium, 10, 7, 6),
        4_000_000.. => (High, 10, 10, 8),
        _ => (Ultra, 28, 40, 16),
    };
    if ao.quality_level != quality {
        ao.quality_level = quality;
        fog.step_count = rays;
        contact.linear_steps = shadow_steps;
    }
    // The window may have changed size while SSR was off at the lake.
    if let Some(mut ssr) = ssr
        && ssr.linear_steps != steps
    {
        ssr.linear_steps = steps;
    }
}

pub fn daylight(
    (walk, skies, time): (Res<Walk>, Res<Skies>, Res<Time>),
    mut sky: Single<(&mut Skybox, &mut DistanceFog, &mut ColorGrading), With<IsDefaultUiCamera>>,
    mut probe: Single<&mut GeneratedEnvironmentMapLight>,
    mut reflections: Single<&mut EnvironmentMapLight>,
    mut sunlight: Single<(&mut DirectionalLight, &mut Transform)>,
    mut lamps: Query<(&Fixture, &mut PointLight)>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    let (image, brightness, intensity, lux, color, position, interior) = match walk.light {
        Light::Day => (
            &skies.day,
            DAY_SKY,
            DAY_REFLECTIONS,
            SUNLIGHT,
            Color::srgb(1., 0.953, 0.91),
            DAY_POSITION,
            0.,
        ),
        Light::Sunset => (
            &skies.sunset,
            1690.,
            1790.,
            8450.,
            Color::srgb(1., 0.834, 0.68),
            SUNSET_POSITION,
            3.8,
        ),
        Light::Dawn => (
            &skies.sunset,
            1135.,
            1270.,
            4530.,
            Color::srgb(1., 0.817, 0.772),
            DAWN_POSITION,
            2.1,
        ),
        Light::Dusk => (
            &skies.dusk,
            194.,
            139.,
            181.,
            Color::srgb(0.55, 0.73, 1.),
            DAY_POSITION,
            8.,
        ),
    };
    let (sky, fog, grade) = &mut *sky;
    // Use Skybox's shared transform as a wrapping clock (one turn = one tile).
    // Only the phase reaches the cloud planes, never a rotated viewing ray.
    let speed = if walk.wind { 0.00375 } else { 0.0015 };
    sky.rotation = (Quat::from_rotation_y(speed * time.delta_secs()) * sky.rotation).normalize();
    // Open the view onto the opposite bank gradually during the descent.
    let open = ((-walk.position.y + 3.) / 14.).clamp(0., 1.);
    // Grade the finished HDR scene once, including the lake's reflection.
    // Keep rose dawn and amber sunset distinct with the same warm cubemap.
    // Fade back to the neutral cottage settings at the top of the path.
    let (ev, temperature, tint) = match walk.light {
        Light::Day => (0., 0., 0.),
        Light::Dawn => (0.06, 0.023, 0.013),
        Light::Sunset => (-0.23, 0.041, -0.020),
        Light::Dusk => (1.25, 0.006, -0.003),
    };
    grade.global.exposure = ev * open;
    grade.global.temperature = temperature * open;
    grade.global.tint = tint * open;
    grade.global.post_saturation = if walk.light == Light::Dusk {
        1. - 0.14 * open
    } else {
        1.
    };
    fog.falloff = FogFalloff::Linear {
        start: 6.5 + open * 13.5,
        end: 38. + open * 135.,
    };
    if probe.environment_map == *image
        && sky.brightness == brightness
        && !lamps
            .iter()
            .any(|(l, bulb)| bulb.intensity != l.0 * interior)
    {
        return;
    }
    ambient.brightness = match walk.light {
        Light::Day => 765.,
        Light::Sunset => 546.,
        Light::Dusk => 129.,
        Light::Dawn => 431.,
    };
    fog.color = match walk.light {
        Light::Dawn => Color::srgba(0.86, 0.64, 0.65, 0.38),
        Light::Day => DAY_HAZE,
        Light::Sunset => Color::srgba(0.6, 0.55, 0.49, 0.26),
        Light::Dusk => Color::srgba(0.22, 0.31, 0.48, 0.44),
    };
    sky.brightness = brightness;
    probe.environment_map = image.clone();
    probe.intensity = intensity;
    reflections.intensity = intensity;
    let (sun, transform) = &mut *sunlight;
    sun.illuminance = lux;
    sun.color = color;
    **transform = Transform::from_translation(position).looking_at(Vec3::ZERO, Vec3::Y);
    for (fixture, mut lamp) in &mut lamps {
        lamp.intensity = fixture.0 * interior;
        lamp.shadow_maps_enabled = interior > 0. && fixture.0 > 8000.;
    }
}

// Near cascades follow the eye for the room and railing. Keep the woodland
// projection stable as the camera crosses the threshold. In reverse Z the
// plane closest to the light is 1. The depth extent includes tall casters.
pub fn anchor_shadows(
    mut sun: Single<(&GlobalTransform, &mut bevy::light::Cascades), With<DirectionalLight>>,
    map: Res<bevy::light::DirectionalLightShadowMap>,
) {
    let (tf, layers) = &mut *sun;
    let rotation = tf.rotation();
    let center = Vec3::new(0., 6., -5.);
    let world = Mat4::from_rotation_translation(rotation, center + rotation * Vec3::Z * 48.);
    let view = world.inverse();
    for layers in layers.cascades.values_mut() {
        if let Some(c) = layers.last_mut() {
            let extent = 55.;
            let clip = bevy::math::proj::orthographic(-extent, extent, -extent, extent, 96., 0.);
            c.world_from_cascade = world;
            c.clip_from_cascade = clip;
            c.clip_from_world = clip * view;
            c.texel_size = extent * 2. / map.size as f32;
        }
    }
}

#[derive(Resource)]
pub struct ForestReady;

#[derive(Resource, Default)]
pub struct Loading {
    room: usize,
    forest: usize,
    bulbs: Bulb,
}
impl Loading {
    pub fn new(room: usize, forest: usize) -> Self {
        Self {
            room,
            forest,
            ..default()
        }
    }
}

#[derive(Component)]
pub struct PineCrown;

// Cover the buildings and beach with a two metre margin. The sun always
// shines towards the lake, so trees beyond the shore cannot shade the site.
// Project onto the axis across the light to catch long shadows on the sand.
fn casts_on_site(root: Vec2, sun: Vec3) -> bool {
    let site = Rect::new(-20., -16., 12., 10.).inflate(2.);
    if root.y < site.min.y {
        return false;
    }
    let offset = root - site.center();
    let across = sun.xz().perp();
    site.contains(root)
        || (sun.y < 0.5
            && offset.dot(sun.xz()) > 0.
            && offset.dot(across).abs() <= site.half_size().dot(across.abs()))
}

#[test]
fn distant_crowns_only_cast_towards_the_site_at_low_sun() {
    let sunset = SUNSET_POSITION.normalize();
    let west = Vec2::new(-33., 4.);
    for light in [DAWN_POSITION, DAY_POSITION, SUNSET_POSITION] {
        assert!(light.z > 0.);
        assert!(!casts_on_site(Vec2::new(11., -20.), light.normalize()));
    }
    assert!(casts_on_site(Vec2::new(33., 4.), DAWN_POSITION.normalize()));
    assert!(casts_on_site(Vec2::new(-12., 0.), DAY_POSITION.normalize()));
    assert!(!casts_on_site(west, DAY_POSITION.normalize()));
    assert!(casts_on_site(west, sunset));
    assert!(!casts_on_site(-west, sunset));
    assert!(!casts_on_site(Vec2::new(-33., -40.), sunset));
}

// Tree roots are static. Only a change of sun direction can change the set.
pub fn pine_shadows(
    mut commands: Commands,
    sun: Single<&GlobalTransform, With<DirectionalLight>>,
    crowns: Query<(Entity, &GlobalTransform, Has<NotShadowCaster>), With<PineCrown>>,
    mut previous: Local<Option<Dir3>>,
) {
    let direction = sun.back();
    if *previous == Some(direction) {
        return;
    }
    *previous = Some(direction);
    for (entity, tree, skipped) in &crowns {
        let casts = casts_on_site(tree.translation().xz(), *direction);
        if casts && skipped {
            commands.entity(entity).remove::<NotShadowCaster>();
        } else if !casts && !skipped {
            commands.entity(entity).insert(NotShadowCaster);
        }
    }
}

// The tree meshes and flat background silhouettes share a glTF material name.
fn far_silhouette(material: &StandardMaterial) -> bool {
    material
        .base_color_texture
        .as_ref()
        .and_then(Handle::path)
        .is_some_and(|path| path.path().ends_with("taiga-silhouettes.png"))
}

pub fn prepare_forest(
    event: On<WorldInstanceReady>,
    walk: Res<Walk>,
    children: Query<&Children>,
    mut commands: Commands,
    meshes: Query<(Entity, &GltfMaterialName, &MeshMaterial3d<StandardMaterial>)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (mut moving, mut sand): (
        ResMut<Assets<breeze::Moving>>,
        ResMut<Assets<crate::water::SandFringe>>,
    ),
) {
    let mut shared = std::collections::HashMap::new();
    let mut fringe = None;
    for entity in children.iter_descendants(event.entity) {
        let Ok((_, name, mat)) = meshes.get(entity) else {
            continue;
        };
        commands.entity(entity).insert(crate::portal::Exterior);
        if name.0 == "Sand fringe" {
            // Blend sand onto the bed before drawing the water. In Bevy's
            // view-Z sort, 72 m exceeds the 64.4 m maximum separation of
            // their mesh centres at any angle. The 1.5 mm lift covers the
            // corresponding reverse-Z depth bias throughout the site.
            if let Some(base) = materials.get(&mat.0) {
                let handle = fringe.get_or_insert_with(|| {
                    let mut base = base.clone();
                    base.depth_bias = -72.;
                    sand.add(crate::water::SandFringe {
                        base,
                        extension: default(),
                    })
                });
                commands
                    .entity(entity)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert(MeshMaterial3d(handle.clone()));
            }
            continue;
        }
        let skip_shadow = matches!(
            name.0.as_str(),
            "Woodland earth"
                | "Meadow grasses"
                | "Wildflowers"
                | "shrub_02"
                | "shrub_03"
                | "grass_medium_01"
                | "fern_02"
        );
        let foliage = skip_shadow
            || matches!(
                name.0.as_str(),
                "Distant needles" | "Needle clusters" | "Leaf sprays"
            );
        let ground = name.0 == "Woodland earth";
        if !foliage && !matches!(name.0.as_str(), "Dark bark" | "Scots pine") {
            continue;
        }
        let Some(mut base) = materials.get_mut(&mat.0) else {
            continue;
        };
        if skip_shadow || (name.0 == "Distant needles" && far_silhouette(&base)) {
            commands.entity(entity).insert(NotShadowCaster);
        } else if name.0 == "Distant needles" {
            commands.entity(entity).insert(PineCrown);
        }
        if foliage {
            base.reflectance = 0.14;
        }
        if ground {
            continue;
        }
        let handle = shared.entry(mat.0.id()).or_insert_with(|| {
            moving.add(breeze::Moving {
                base: base.clone(),
                extension: breeze::Breeze {
                    wind: u32::from(walk.wind),
                },
            })
        });
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(handle.clone()));
    }
}

// Only the modules present at startup gate the opening sequence.
pub fn forest_loaded(
    _: On<WorldInstanceReady>,
    mut loading: ResMut<Loading>,
    mut commands: Commands,
) {
    loading.forest -= 1;
    if loading.forest == 0 {
        commands.insert_resource(ForestReady);
    }
}

#[derive(Component)]
pub struct Sandals;

pub fn show_sandals(walk: Res<Walk>, mut pairs: Query<&mut Visibility, With<Sandals>>) {
    for mut visible in &mut pairs {
        visible.set_if_neq(if walk.sandals == SandalLocation::Worn {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        });
    }
}

pub fn loaded(
    event: On<WorldInstanceReady>,
    children: Query<&Children>,
    mut loading: ResMut<Loading>,
    mut commands: Commands,
    server: Res<AssetServer>,
    meshes: Query<(&MeshMaterial3d<StandardMaterial>, &GltfMaterialName)>,
    (mut materials, mut pictures): (
        ResMut<Assets<StandardMaterial>>,
        ResMut<crate::home::Pictures>,
    ),
) {
    let lights = &mut loading.bulbs;
    for entity in children.iter_descendants(event.entity) {
        let Ok((mat, name)) = meshes.get(entity) else {
            continue;
        };
        match name.0.as_str() {
            "Art print" | "Bedroom art" => {
                pictures.register(&mat.0, usize::from(name.0 == "Bedroom art"))
            }
            "Desktop display" => {
                if let Some(mut screen) = materials.get_mut(&mat.0) {
                    screen.base_color_texture = Some(server.load("embedded://desktop.png"));
                    screen.base_color = Color::linear_rgb(1.55, 1.55, 1.55);
                }
            }
            "desk_lamp_arm_01_light" => {
                lights.desk = mat.0.clone();
                commands.entity(entity).insert(NotShadowCaster);
            }
            "Smoked oak" => {
                if let Some(mut wood) = materials.get_mut(&mat.0) {
                    // The packed map multiplied oak roughness down to ~0.21.
                    // Keep the normal and AO maps, but keep this satin finish
                    // above the SSR cutoff so occlusions cannot mirror the sky.
                    wood.metallic_roughness_texture = None;
                    wood.perceptual_roughness = 0.69;
                    wood.reflectance = 0.31;
                }
            }
            "Lantern diffuser" => {
                if let Some(mut lantern) = materials.get_mut(&mat.0) {
                    lantern.base_color = Color::srgb(0.60, 0.61, 0.59);
                    lantern.emissive = LinearRgba::rgb(4., 1.61, 0.44);
                }
            }
            "Weathered boards" => {
                if let Some(mut planks) = materials.get_mut(&mat.0) {
                    planks.base_color = Color::linear_rgb(0.24, 0.362, 0.367);
                }
            }
            "modern_ceiling_lamp_01_glass" | "modern_ceiling_globe" => {
                if let Some(mut glass) = materials.get_mut(&mat.0) {
                    glass.base_color_texture = None;
                    glass.base_color = Color::srgb(0.90, 0.89, 0.85);
                    glass.metallic = 0.;
                    glass.perceptual_roughness = 0.64;
                    glass.metallic_roughness_texture = None;
                }
                commands.entity(entity).insert(NotShadowCaster);
            }
            "Codex workspace" | "Terrace attachment" => {
                if let Some(mut screen) = materials.get_mut(&mat.0) {
                    screen.unlit = true;
                    screen.base_color = Color::linear_rgb(1.02, 1.02, 1.02);
                }
            }
            "Glass panes" => {
                // An open slider overlaps the fixed glass. Split the target
                // absorption between the two panes to keep the view at dusk.
                if let Some(mut glass) = materials.get_mut(&mat.0) {
                    glass.unlit = true;
                    glass.fog_enabled = false;
                    glass.base_color = Color::linear_rgba(0.00015, 0.00034, 0.0005, 0.017);
                    glass.metallic = 0.;
                    glass.reflectance = 0.;
                }
                commands.entity(entity).insert(NotShadowCaster);
            }
            "Lantern cover" | "modern_ceiling_lamp_01" => {
                commands.entity(entity).insert(NotShadowCaster);
            }
            _ => {}
        }
        if matches!(
            name.0.as_str(),
            "Warm inset"
                | "Lantern diffuser"
                | "modern_ceiling_lamp_01_glass"
                | "modern_ceiling_globe"
        ) && let Some(material) = materials.get(&mat.0)
            && !lights.covers.iter().any(|(handle, _)| handle == &mat.0)
        {
            lights.covers.push((mat.0.clone(), material.emissive));
        }
    }
    if loading.room > 0 {
        loading.room -= 1;
        if loading.room == 0 {
            commands.insert_resource(std::mem::take(&mut loading.bulbs));
        }
    }
}

pub fn switch_light(
    rules: Res<crate::RoomRules>,
    walk: Res<Walk>,
    bulb: Option<Res<Bulb>>,
    mut light: Single<&mut SpotLight>,
    mut bounce: Single<&mut PointLight, Without<Fixture>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut previous: Local<Option<bool>>,
) {
    let Some(bulb) = bulb else {
        return;
    };
    let intensity = (rules.lamp.intensity)(walk.lit);
    let day = walk.light == Light::Day;
    if *previous != Some(day) || bulb.is_added() {
        for (handle, glow) in &bulb.covers {
            if let Some(mut material) = materials.get_mut(handle) {
                material.emissive = if day { LinearRgba::BLACK } else { *glow };
            }
        }
        *previous = Some(day);
    }
    if light.intensity != intensity || bulb.is_added() {
        light.shadow_maps_enabled = walk.lit;
        light.intensity = intensity;
        bounce.intensity = if walk.lit { 1120. } else { 0. };
        if let Some(mut mat) = materials.get_mut(&bulb.desk) {
            mat.emissive = if walk.lit {
                LinearRgba::rgb(9., 5.2, 2.4)
            } else {
                LinearRgba::BLACK
            };
        }
    }
}
