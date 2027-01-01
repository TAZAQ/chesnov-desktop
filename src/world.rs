//! Layout is authoring data. The live pose belongs to the ECS entity, not
//! its render meshes. Only the visual child inherits the scan's unit scale.
mod fixtures;
mod geometry;
mod linen;
mod packs;
#[cfg(test)]
mod plan;
mod weave;
use crate::{handling::Target, scene, walk::Walk};
use bevy::{asset::io::embedded::EmbeddedAssetRegistry, prelude::*};
use serde::Deserialize;
use std::{collections::BTreeMap, path::PathBuf, sync::LazyLock, time::Duration};

type AssetSource = (&'static str, fn() -> &'static [u8]);
// Keep a single catalogue across validation, spawning and fixture loading.
static ASSETS: &[AssetSource] = include!(concat!(env!("OUT_DIR"), "/models.rs"));
const DEFAULT: &str = include_str!("../assets/world/layout.json");
// High walnut shelf built into house/shell.glb.
const WALL_SHELF: Transform = Transform::from_xyz(-4.32, 2.0085, 2.82);
const WALL_BOARD: Body = Body {
    surface: true,
    ..Body::fixed([0.36, 0.063, 1.45])
};
static BAKED: LazyLock<Layout> = LazyLock::new(|| Layout::parse(DEFAULT).expect("embedded layout"));

#[derive(Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Fixed,
    Slide,
    Carry,
}

/// Full dimensions in metres from the bottom pivot. Body coordinates never
/// inherit visual scale. Round footprints are upright cylinders.
#[derive(Component, Clone, Copy, PartialEq, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    // Support height is measured from the pivot, even on a hollow frame.
    #[serde(skip)]
    pub gap: f32,
    pub mode: Mode,
    pub size: [f32; 3],
    #[serde(default)]
    pub round: bool,
    #[serde(default)]
    pub surface: bool,
    #[serde(default)]
    pub kg: f32,
}

impl Body {
    pub const fn fixed(size: [f32; 3]) -> Self {
        Self {
            size,
            gap: 0.,
            mode: Mode::Fixed,
            round: false,
            surface: false,
            kg: 0.,
        }
    }

    pub fn half(self) -> Vec3 {
        Vec3::from(self.size) * 0.5
    }
    pub fn blocks(self, pose: Transform, p: Vec2, radius: f32) -> bool {
        if self.mode == Mode::Carry {
            return false;
        }
        let d = p - pose.translation.xz();
        let half = self.half();
        if self.round {
            return d.length_squared() < (half.x + radius).powi(2);
        }
        let local = pose.rotation.inverse() * Vec3::new(d.x, 0., d.y);
        local
            .xz()
            .abs()
            .cmple(half.xz() + Vec2::splat(radius))
            .all()
    }
}

#[derive(Component)]
pub struct Object(pub String);

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    id: String,
    model: String,
    at: [f32; 3],
    yaw: f32,
    #[serde(default = "unit")]
    scale: f32,
    parent: Option<String>,
    body: Option<Body>,
    #[serde(skip)]
    geometry: Option<std::sync::Arc<geometry::Geometry>>,
}
fn unit() -> f32 {
    1.
}

impl Part {
    fn pose(&self) -> Transform {
        Transform::from_translation(self.at.into())
            .with_rotation(Quat::from_rotation_y(self.yaw.to_radians()))
    }
    fn interaction_body(&self) -> Option<Body> {
        // The articulated arm and shade have their own panels above the clamp.
        let b = self.body?;
        match self.model.as_str() {
            "props/lamp" => Some(Body {
                size: [0.064, 0.11, 0.064].map(|v| v * self.scale),
                ..b
            }),
            "furniture/desk" => Some(Body {
                gap: 0.732 * self.scale,
                ..b
            }),
            "furniture/office-chair" | "furniture/armchair" => {
                let size = if self.model == "furniture/office-chair" {
                    [0.474, 0.489, 0.442]
                } else {
                    [0.68, 0.525, 0.562]
                };
                Some(Body {
                    size: size.map(|v| v * self.scale),
                    surface: true,
                    round: false,
                    ..b
                })
            }
            "furniture/bed" => Some(Body {
                surface: true,
                ..Body::fixed([1.52, 0.542, 2.2].map(|v| v * self.scale))
            }),
            _ => Some(b),
        }
    }

    // Board origins and tops in the unscaled GLB's local frame.
    fn boards(&self) -> impl Iterator<Item = (Body, Transform)> + '_ {
        let panels: &[([f32; 3], [f32; 3], bool)] = match self.model.as_str() {
            "furniture/office-chair" => &[
                ([0., 0.46, -0.241], [0.48, 0.65, 0.075], false),
                ([0., 1.10, -0.267], [0.34, 0.16, 0.048], false),
                ([-0.284, 0.433, 0.], [0.082, 0.287, 0.274], false),
                ([0.284, 0.433, 0.], [0.082, 0.287, 0.274], false),
            ],
            "furniture/armchair" => &[
                ([0., 0.45, -0.286], [0.77, 0.336, 0.18], false),
                ([0., 0.77, -0.409], [0.754, 0.397, 0.21], false),
                ([-0.422, 0.32, 0.1], [0.113, 0.406, 0.762], false),
                ([0.422, 0.32, 0.1], [0.113, 0.406, 0.762], false),
            ],
            "nature/pavilion" => &[
                ([-0.896, 0., -0.08], [0.382, 0.4, 1.7], true),
                ([0.896, 0., -0.08], [0.382, 0.4, 1.7], true),
                ([0., 0.679, 0.], [1.16, 0.064, 0.812], true),
                ([0., 0., 0.], [0.17, 0.679, 0.17], false),
                ([-1.19, 0., 0.], [0.092, 0.72, 2.01], false),
                ([1.19, 0., 0.], [0.092, 0.72, 2.01], false),
                ([0., 0., -1.04], [2.43, 2.14, 0.06], false),
            ],
            "furniture/bed" => &[([0., 0.33, 1.041], [1.507, 0.848, 0.118], false)],
            _ => fixtures::panels(&self.model),
        };
        // Buildings have authoring pivots away from the floor centre. Convert
        // surveyed fixtures to that local space once, before parenting them.
        let frame = match self.model.as_str() {
            "house/cookhouse" | "house/banya" | "house/bath" | "house/kitchen"
            | "nature/pavilion" => {
                let origin = BAKED.0[&self.id].pose();
                let rotation = origin.rotation.inverse();
                let inverse = Transform::from_translation(rotation * -origin.translation)
                    .with_rotation(rotation);
                if self.model == "nature/pavilion" {
                    inverse * crate::garden::pavilion()
                } else {
                    inverse
                }
            }
            _ => Transform::IDENTITY,
        };
        panels.iter().map(move |&(at, size, surface)| {
            (
                Body {
                    surface,
                    ..Body::fixed(size.map(|v| v * self.scale))
                },
                frame * Transform::from_translation(Vec3::from(at) * self.scale),
            )
        })
    }
    fn cloneable(&self) -> bool {
        self.geometry.is_some()
            || self.model.starts_with("furniture/")
            || matches!(
                self.model.as_str(),
                "props/vase"
                    | "props/succulent"
                    | "props/books"
                    | "props/plant-broad"
                    | "props/plant-tall"
                    | "props/notebook"
                    | "props/notebook-closed"
            )
    }
    fn outside(&self) -> bool {
        self.model.starts_with("nature/")
    }
}

#[derive(Resource, Clone)]
pub struct Layout(BTreeMap<String, Part>);

impl Layout {
    fn parse(json: &str) -> Result<Self, String> {
        let mut items: Vec<Part> =
            serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
        // The beach follows the baked shoreline, including in older editable house layouts.
        items.extend(
            serde_json::from_str::<Vec<Part>>(include_str!("../assets/world/beach.json"))
                .map_err(|e| e.to_string())?,
        );
        Self::new(items)
    }
    fn new(items: impl IntoIterator<Item = Part>) -> Result<Self, String> {
        let mut map = BTreeMap::new();
        for part in items {
            if part.id.is_empty() || map.contains_key(&part.id) {
                return Err(format!("invalid or duplicate id {}", part.id));
            }
            if part.geometry.is_none()
                && !ASSETS
                    .iter()
                    .any(|(name, _)| name.strip_suffix(".glb") == Some(part.model.as_str()))
            {
                return Err(format!("unknown model {}", part.model));
            }
            if !part.at.iter().all(|v| v.abs() <= 250.)
                || part.yaw.abs() > 3600.
                || !(0.01..=10.).contains(&part.scale)
                || part.body.is_some_and(|b| {
                    !b.size.iter().all(|v| *v > 0. && *v <= 32.)
                        || b.mode != Mode::Fixed && !(0.001..=500.).contains(&b.kg)
                        || b.round && b.size[0] != b.size[2]
                })
            {
                return Err(format!("invalid dimensions/pose for {}", part.id));
            }
            map.insert(part.id.clone(), part);
        }
        // A mouse can rest on a mat on the worktop. Bound the depth and
        // reject cycles before any of the hierarchy reaches Bevy.
        for part in map.values() {
            let mut parent = part.parent.as_ref();
            let mut depth = 0;
            while let Some(key) = parent {
                let Some(base) = map.get(key).filter(|p| p.body.is_some_and(|b| b.surface)) else {
                    return Err(format!("invalid support for {}", part.id));
                };
                depth += 1;
                if depth > 16 || key == &part.id {
                    return Err(format!("cyclic or deep support for {}", part.id));
                }
                parent = base.parent.as_ref();
            }
        }
        Ok(Self(map))
    }
    fn editable(json: &str) -> Result<Self, String> {
        Self::parse(json)?.validate()
    }
    fn validate(self) -> Result<Self, String> {
        let layout = self;
        for (id, original) in &BAKED.0 {
            let item = layout.0.get(id).ok_or_else(|| format!("missing {id}"))?;
            // Navigation is baked for the forest. Named interaction anchors
            // and the lighting rig depend on their original models.
            if original.outside() && item != original
                || item.model != original.model
                    && (!original.model.starts_with("furniture/")
                        || !item.model.starts_with("furniture/"))
                || item.outside() != original.outside()
                || item.parent != original.parent
                || item.body.map(|b| b.mode) != original.body.map(|b| b.mode)
            {
                return Err(format!("incompatible module {id}"));
            }
        }
        for item in layout.0.values() {
            if !BAKED.0.contains_key(&item.id)
                && (!item.cloneable()
                    || item
                        .parent
                        .as_ref()
                        .is_some_and(|id| !BAKED.0.contains_key(id)))
            {
                return Err(format!("invalid extra instance: {}", item.id));
            }
        }
        Ok(layout)
    }
}

/// A snapshot of the actual poses for the walk controller, including
/// headless path tests. No mesh inspection or entity queries per footstep.
#[derive(Default, Clone)]
pub struct Room {
    pub lamp: Vec3,
    pub clamp: Option<Entity>,
    pub display: Transform,
    pub bed: Transform,
    beds: Vec<(Transform, f32)>,
    rug: Transform,
    pub polished: Option<Entity>,
    faces: std::collections::HashMap<Entity, (Body, Vec3)>,
    pub solids: Vec<(Body, Transform)>,
    pub ball_parts: Vec<(Body, Transform)>,
    pub targets: Vec<Target>,
    pub seats: Vec<crate::seating::Seat>,
    pub desk: Option<crate::lift::Desk>,
    pub desk_parts: Vec<(Body, Transform)>,
}
impl Room {
    fn with_stand() -> Self {
        Self {
            solids: vec![crate::handling::stand::BASE],
            ..default()
        }
    }

    pub fn floor(&self, p: Vec2) -> f32 {
        let local = self.rug.rotation.inverse() * (Vec3::new(p.x, 0., p.y) - self.rug.translation);
        if local.x.abs() < 1.51 && local.z.abs() < 1.66 {
            self.rug.translation.y + 0.024
        } else {
            crate::garden::level(p)
        }
    }

    pub fn bedding(&self, base: Transform) -> Option<f32> {
        self.beds
            .iter()
            .find(|(t, _)| t.translation.distance_squared(base.translation) < 1e-8)
            .map(|&(_, s)| s)
    }

    pub fn top(&self, surface: Body, base: Transform, item: Body, pose: Transform) -> f32 {
        if let Some(scale) = self.bedding(base) {
            let at = base.rotation.inverse() * (pose.translation - base.translation) / scale;
            let turn = (base.rotation.inverse() * pose.rotation)
                .to_euler(EulerRot::YXZ)
                .0;
            return base.translation.y
                + scale * linen::support(at.xz(), item.half().xz() / scale, turn, item.round);
        }
        if let Some(seat) = self.seats.iter().find(|s| s.is_lounge_at(base.translation)) {
            let local = base.rotation.inverse() * (pose.translation - base.translation);
            let edge = local.z + item.half().xz().min_element().min(0.13);
            return base.translation.y
                + seat.scale * (0.515 + 0.19 * (edge / seat.scale).clamp(0., 0.45));
        }
        base.translation.y + surface.size[1]
    }

    pub fn face(&self, id: Entity, b: Body) -> Body {
        self.faces.get(&id).map_or(b, |f| f.0)
    }
    pub fn center_of_mass(&self, id: Entity) -> Vec3 {
        self.faces.get(&id).map_or(Vec3::ZERO, |f| f.1)
    }
    // Each column carries its own mass and all the mass above it. Reduce
    // directly into each ancestor's frame, independent of ECS query order.
    fn payloads(&mut self, bodies: &crate::handling::Bodies) {
        let mut moments = std::collections::HashMap::<Entity, (Vec3, f32)>::new();
        for (id, b, global, parent) in bodies {
            if b.mode != Mode::Carry {
                continue;
            }
            let point = global.transform_point(self.center_of_mass(id));
            let mut next = parent;
            while let Some(parent) = next {
                let Ok((base, other, at, ancestor)) = bodies.get(parent.parent()) else {
                    break;
                };
                if other.mode != Mode::Carry {
                    break;
                }
                let (moment, mass) = moments
                    .entry(base)
                    .or_insert_with(|| (self.center_of_mass(base) * other.kg, other.kg));
                *moment += at.rotation().inverse() * (point - at.translation()) * b.kg;
                *mass += b.kg;
                next = ancestor;
            }
        }
        for (id, (moment, mass)) in moments {
            if let Ok((_, body, ..)) = bodies.get(id) {
                self.faces.entry(id).or_insert((*body, Vec3::ZERO)).1 = (moment / mass).with_y(0.);
            }
        }
    }
    fn record(&mut self, id: Entity, part: &Part, pose: Transform) {
        match part.id.as_str() {
            "lamp" => {
                self.clamp = Some(id);
                self.lamp = pose.transform_point(Vec3::new(0., 0.692, -0.177));
            }
            "laptop" => self.display = pose * Transform::from_xyz(0., 0.137, -0.156),
            "bed" => self.bed = pose,
            "cabinet" => self.polished = Some(id),
            "rug" => self.rug = pose,
            _ => {}
        }
        // The player can step over small props. The ball still hits them.
        if part.model == "furniture/bed" {
            self.beds.push((pose, part.scale));
        }
        if let Some(mut body) = part.body
            && id != Entity::PLACEHOLDER
        {
            let surface = match part.model.as_str() {
                "props/laptop" => Some(([0.382, 0.021, 0.261], -0.038)),
                "props/beer" | "props/zero" => Some(([0.03, 0.296, 0.03], 0.)),
                "props/vase" => {
                    Some(([body.size[0] * 0.63, body.size[1], body.size[2] * 0.63], 0.))
                }
                _ => None,
            };
            if let Some((size, z)) = surface {
                body.size = size;
                self.faces.insert(id, (body, Vec3::Z * z));
            }
        }
        let first = self.solids.len();
        for (i, (body, local)) in part.boards().enumerate() {
            let at = pose * local;
            let index = self.solids.len();
            self.solids.push((body, at));
            let heading = match (part.model.as_str(), i) {
                ("house/library", 0) => -65.,
                ("house/cookhouse", 0) => -90.,
                ("house/cookhouse", 1) => 90.,
                ("house/cookhouse", 2) => 180.,
                ("house/banya", 0) => 0.,
                ("house/banya", 1) => 180.,
                _ => continue,
            };
            self.seats
                .push(crate::seating::Seat::fixed(id, i, at, heading, body, index));
        }
        if let Some(b) = part.interaction_body() {
            if b.mode != Mode::Carry {
                self.solids.push((b, pose));
            } else {
                self.targets.push(if part.id == "monitor" {
                    Target::display(id, b, pose)
                } else {
                    Target::prop(id, b, pose, part.model == "props/laptop")
                });
            }
        }
        match part.model.as_str() {
            "house/shell" => self.ball_parts.push((WALL_BOARD, pose * WALL_SHELF)),
            "furniture/office-chair" | "furniture/armchair" => {
                if let Some(body) = part.body {
                    self.seats.push(crate::seating::Seat::chair(
                        id,
                        pose,
                        part.scale,
                        body,
                        part.model == "furniture/office-chair",
                        first..self.solids.len(),
                    ));
                }
            }
            "nature/sunbed" => {
                if let Some(body) = part.body {
                    self.seats.push(crate::seating::Seat::sunbed(
                        id,
                        pose,
                        body,
                        first..self.solids.len(),
                    ));
                }
            }
            "furniture/sofa" => {
                if let Some(body) = part.body {
                    self.seats.push(crate::seating::Seat::sofa(
                        id,
                        pose,
                        body,
                        first..self.solids.len(),
                    ));
                }
            }
            "nature/pavilion" => {
                for side in [-1, 1] {
                    self.seats.push(crate::seating::Seat::bench(id, side));
                }
            }
            "furniture/desk" if part.id == "workbench" => {
                let desk = crate::lift::Desk {
                    id,
                    pose,
                    scale: part.scale,
                    base: part.at[1],
                    screen: Some(Transform::from_xyz(0.005, 0.806, -0.210)),
                };
                self.desk = Some(desk);
                self.desk_parts.extend(desk.frame());
            }
            _ => {}
        }
        if part.model == "house/pendant" {
            self.targets
                .push(Target::pendant(id, pose, part.pose(), part.scale));
        }

        // Local dimensions taken from the GLBs. These follow the same live
        // pose as their visual child, including a moved or modded desk.
        let parts = if part.model == "furniture/desk" {
            &mut self.desk_parts
        } else {
            &mut self.ball_parts
        };
        let mut panel = |size: [f32; 3], offset: Vec3, tilt: f32| {
            let frame = Transform::from_translation(offset * part.scale)
                .with_rotation(Quat::from_rotation_x(tilt));
            parts.push((Body::fixed(size.map(|v| v * part.scale)), pose * frame));
        };
        match part.model.as_str() {
            "furniture/desk" => {
                if part.id == "workbench" {
                    let (size, at, tilt) = crate::lift::panel::collider();
                    panel(size, at, tilt);
                    panel([0.128, 0.044, 0.052], Vec3::new(1.09, 0.710, 0.505), 0.);
                }
                if part.id == "workbench" {
                    panel([0.26, 0.5, 0.488], Vec3::new(-0.739, 0.235, 0.), 0.);
                    panel([0.495, 0.102, 0.127], Vec3::new(-0.34, 0.645, -0.43), 0.);
                }
            }
            "house/deck" => {
                panel([9.02, 1.79, 0.14], Vec3::new(0., -0.69, -5.985), 0.);
                // Leave both bridges open, including for low throws.
                for (x, z0, z1) in [
                    (4.43, -6., -4.75),
                    (4.43, -2.95, -2.),
                    (-4.43, -6., -4.88),
                    (-4.43, -2.12, -2.),
                ] {
                    panel(
                        [0.14, 1.79, z1 - z0],
                        Vec3::new(x, -0.69, (z0 + z1) * 0.5),
                        0.,
                    );
                }
            }
            "house/crossings" => {
                // Guard the landing, leaving the two flights and kitchen door clear.
                for (x, z, width, depth) in [
                    (-11.525, -3.25, 2.87, 0.10),
                    (-10.05, -5.495, 0.10, 1.61),
                    (-11.55, -6.99, 0.10, 1.22),
                    (-12.25, -7.65, 1.40, 0.10),
                ] {
                    panel([width, 1.79, depth], Vec3::new(x, -2.81, z), 0.);
                }
            }
            _ => {}
        }
    }
    pub fn initial() -> Self {
        static ROOM: LazyLock<Room> = LazyLock::new(|| {
            let mut room = Room::with_stand();
            for part in BAKED.0.values() {
                let mut pose = part.pose();
                let mut base = &part.parent;
                while let Some(id) = base {
                    pose = BAKED.0[id].pose() * pose;
                    base = &BAKED.0[id].parent;
                }
                room.record(Entity::PLACEHOLDER, part, pose);
            }
            room
        });
        ROOM.clone()
    }
}

#[test]
fn embedded_models_have_all_external_textures() {
    for &(path, load) in ASSETS {
        if !path.ends_with(".glb") {
            continue;
        }
        let model = gltf::Gltf::from_slice(load()).unwrap_or_else(|e| panic!("{path}: {e}"));
        for image in model.images() {
            if let gltf::image::Source::Uri { uri, .. } = image.source() {
                // Every built-in model lives one directory below the asset root.
                let key = uri.strip_prefix("../").expect("relative world texture");
                assert!(
                    ASSETS.iter().any(|(name, _)| *name == key),
                    "{path}: missing {key}"
                );
            }
        }
    }
}

#[test]
fn world_inventory_and_supports() {
    let parts = &BAKED.0;
    assert_eq!(parts.len(), 85);
    for (mode, count) in [(Mode::Slide, 7), (Mode::Carry, 36), (Mode::Fixed, 17)] {
        assert_eq!(
            parts
                .values()
                .filter(|p| p.body.is_some_and(|b| b.mode == mode))
                .count(),
            count
        );
    }
    for (child, parent) in [
        ("mat", "workbench"),
        ("keyboard", "mat"),
        ("mouse", "mat"),
        ("monitor", "workbench"),
        ("pillow-ivory", "sofa"),
        ("pillow-rust", "sofa"),
        ("beach-cola", "beach-table"),
    ] {
        assert_eq!(parts[child].parent.as_deref(), Some(parent));
    }
}

#[test]
fn nested_desktop_supports_reject_loops() {
    let mut parts = BAKED.0.clone();
    assert_eq!(parts["keyboard"].parent.as_deref(), Some("mat"));
    parts.get_mut("mat").unwrap().parent = Some("keyboard".to_owned());
    assert!(matches!(Layout::new(parts.into_values()),Err(msg) if msg.contains("cyclic")));
}

#[test]
fn heavy_load_shifts_the_rotated_stack_past_its_support() {
    use bevy::ecs::system::RunSystemOnce;
    let mut world = World::new();
    let body = Body {
        mode: Mode::Carry,
        kg: 1.,
        surface: true,
        ..Body::fixed([0.6, 0.15, 0.3])
    };
    let root = Transform::from_xyz(2., 0., 1.).with_rotation(Quat::from_rotation_y(1.1));
    let bottom = world.spawn((body, GlobalTransform::from(root))).id();
    let offset = root * Transform::from_xyz(0.1, 0.15, 0.);
    let middle = world
        .spawn((body, GlobalTransform::from(offset), ChildOf(bottom)))
        .id();
    let top = offset * Transform::from_xyz(0.1, 0.15, 0.);
    world.spawn((
        Body { kg: 8., ..body },
        GlobalTransform::from(top),
        ChildOf(middle),
    ));
    world
        .run_system_once(move |bodies: crate::handling::Bodies| {
            let mut room = Room::default();
            room.payloads(&bodies);
            let mass = room.center_of_mass(bottom);
            assert!(mass.distance(Vec3::X * 0.17) < 0.0001);
            let support = Body::fixed([0.3, 0.5, 0.3]);
            assert!(support.overhang(mass.xz()).x > 0.019);
            assert_eq!(
                support.overhang(room.center_of_mass(middle).xz()),
                Vec2::ZERO
            );
        })
        .unwrap();
}
pub(crate) fn sync_room(
    changes: Query<(), (With<Object>, Changed<GlobalTransform>)>,
    mut removed: RemovedComponents<Object>,
    objects: Query<(Entity, &Object, &GlobalTransform)>,
    bodies: crate::handling::Bodies,
    books: Query<(&crate::library::Book, &Body)>,
    layout: Res<Layout>,
    mut walk: ResMut<Walk>,
) {
    if removed.read().count() == 0
        && changes.is_empty()
        && !layout.is_changed()
        && !walk
            .room
            .targets
            .first()
            .is_some_and(|p| p.id == Entity::PLACEHOLDER)
    {
        return;
    }
    let mut room = Room::with_stand();
    let mut display = None;
    for (entity, id, pose) in &objects {
        if id.0 == "monitor" {
            display = Some(*pose);
        }
        if let Ok((book, body)) = books.get(entity) {
            let t = pose.compute_transform();
            if book.shelved {
                room.ball_parts.push((*body, t));
            } else {
                room.targets.push(Target::prop(entity, *body, t, false));
            }
        } else if let Some(part) = layout.0.get(&id.0) {
            room.record(entity, part, pose.compute_transform());
        }
    }
    if let Some(desk) = room.desk.as_mut() {
        desk.screen = display
            .map(|t| t.reparented_to(&GlobalTransform::from(desk.pose)))
            .filter(|t| {
                t.translation.x.abs() <= 1.19
                    && t.translation.z.abs() < 0.54
                    && (0.79..1.02).contains(&t.translation.y)
            });
    }
    room.payloads(&bodies);
    walk.room = room;
}

type LoadResult = Result<Option<(Layout, packs::Report)>, String>;
#[derive(Resource, Default)]
pub struct Live {
    pub path: Option<PathBuf>,
    pub mods: Option<PathBuf>,
    last: String,
    task: Option<bevy::tasks::Task<(String, LoadResult, bool)>>,
    next: Duration,
    pub message: String,
    pub until: Duration,
}

impl Live {
    // Queue the exact snapshot read by the preview, even if the editor saves
    // again before the next frame. The regular reload system applies it.
    #[cfg(test)]
    pub(crate) fn draft(json: &str) -> Result<Self, String> {
        let layout = Layout::editable(json)?;
        let task = bevy::tasks::IoTaskPool::get()
            .spawn(async move { (String::new(), Ok(Some((layout, default()))), false) });
        Ok(Self {
            task: Some(task),
            ..default()
        })
    }

    #[cfg(test)]
    pub(crate) fn draft_pending(&self) -> bool {
        self.task.is_some()
    }

    #[cfg(test)]
    pub(crate) fn benchmark(dir: PathBuf) -> Self {
        Self {
            mods: Some(dir),
            ..default()
        }
    }
    pub fn check(folder: &std::path::Path) -> Result<(), String> {
        let (scene, report) = packs::load(folder, BAKED.clone())?;
        println!(
            "{} objects. Load order: {}",
            scene.0.len(),
            report.order.join(", ")
        );
        for conflict in report.conflicts {
            println!("Override: {conflict}");
        }
        Ok(())
    }
    fn read(
        path: Option<PathBuf>,
        mods: Option<PathBuf>,
        last: &mut String,
        force: bool,
    ) -> LoadResult {
        let base = if let Some(path) = path {
            let json = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            if !force && *last == json {
                return Ok(None);
            }
            *last = json;
            Layout::editable(last)?
        } else {
            BAKED.clone()
        };
        if let Some(path) = mods {
            packs::load(&path, base).map(Some)
        } else {
            Ok(Some((base, default())))
        }
    }

    fn initial(&mut self) -> Option<Layout> {
        let result = Self::read(self.path.clone(), self.mods.clone(), &mut self.last, true);
        self.accept(result, Duration::ZERO)
    }

    fn poll(&mut self, force: bool, now: Duration) -> Option<(Layout, bool)> {
        if force || (self.task.is_none() && self.path.is_some() && now >= self.next) {
            self.next = now + Duration::from_millis(300);
            let path = self.path.clone();
            let mods = self.mods.clone();
            let mut last = self.last.clone();
            self.task = Some(bevy::tasks::IoTaskPool::get().spawn(async move {
                let result = Self::read(path, mods, &mut last, force);
                (last, result, force)
            }));
        }
        let (last, result, reset) =
            bevy::tasks::block_on(bevy::tasks::poll_once(self.task.as_mut()?))?;
        self.task = None;
        self.last = last;
        self.accept(result, now).map(|layout| (layout, reset))
    }

    fn accept(&mut self, result: LoadResult, now: Duration) -> Option<Layout> {
        match result {
            Ok(None) => None,
            Ok(Some((layout, report))) => {
                self.message = format!(
                    "Сцена обновлена   ·   Модов {}   ·   Переопределений {}",
                    report.order.len(),
                    report.conflicts.len()
                );
                for conflict in report.conflicts {
                    info!("Override: {conflict}");
                }
                if now != Duration::ZERO {
                    self.until = now + Duration::from_secs(3);
                }
                Some(layout)
            }
            Err(error) => {
                self.message = format!(
                    "Ошибка загрузки   ·   {}",
                    error.chars().take(78).collect::<String>()
                );
                self.until = now + Duration::from_secs(10);
                warn!("Layout unchanged: {error}");
                None
            }
        }
    }
}

pub fn install(app: &mut App) {
    weave::install(app);
    app.add_systems(Startup, spawn)
        .add_systems(PostUpdate, sync_room.after(TransformSystems::Propagate))
        .add_systems(
            Update,
            reload.before(crate::input).run_if(resource_exists::<Live>),
        );
}

fn visual(commands: &mut Commands, server: &AssetServer, root: Entity, p: &Part) {
    if let Some(geometry) = &p.geometry {
        let mesh = geometry.mesh();
        commands.queue(move |world: &mut World| {
            let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
            let mat = world
                .resource_mut::<Assets<StandardMaterial>>()
                .add(StandardMaterial {
                    perceptual_roughness: 0.43,
                    ..default()
                });
            world.spawn((ChildOf(root), Visual, Mesh3d(handle), MeshMaterial3d(mat)));
        });
        return;
    }
    if p.id == "workbench" && p.model == "furniture/desk" {
        crate::lift::panel::attach(commands, root, p.scale);
    }
    let path = format!("embedded://{}.glb", p.model);
    let mut child = commands.spawn((
        ChildOf(root),
        Visual,
        Transform::from_scale(Vec3::splat(p.scale)),
        WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(path))),
    ));
    child.observe(crate::silhouette::prepare);
    if p.model == "furniture/office-chair" {
        child.observe(weave::prepare);
    }
    if matches!(
        p.model.as_str(),
        "furniture/office-chair" | "furniture/desk"
    ) {
        child.observe(crate::lift::link_parts);
    }
    if p.outside() {
        child
            .observe(scene::prepare_forest)
            .observe(scene::forest_loaded);
    } else {
        child.observe(scene::loaded);
    }
}

#[derive(Component)]
pub(crate) struct Visual;

fn add(commands: &mut Commands, server: &AssetServer, p: &Part) -> Entity {
    let mut entity = commands.spawn((
        Object(p.id.clone()),
        Name::new(p.id.clone()),
        p.pose(),
        Visibility::Inherited,
    ));
    if let Some(body) = p.interaction_body() {
        entity.insert(body);
    }
    if let Some(leaf) = crate::home::Leaf::from_part(&p.id, p.pose()) {
        entity.insert(leaf);
    }
    if p.id == "sandals" {
        entity.insert(scene::Sandals);
    }
    if p.id == "cabinet" {
        entity.insert(crate::library::Shelf);
    }
    let id = entity.id();
    if p.id == "shell" {
        commands.spawn((ChildOf(id), WALL_BOARD, WALL_SHELF));
    }
    for (body, local) in p.boards() {
        commands.spawn((ChildOf(id), body, local));
    }
    visual(commands, server, id, p);
    scene::attach_lights(commands, id, &p.id);
    id
}

fn spawn(
    mut commands: Commands,
    registry: Res<EmbeddedAssetRegistry>,
    server: Res<AssetServer>,
    live: Option<ResMut<Live>>,
) {
    for &(path, load) in ASSETS {
        registry.insert_asset(format!("assets/world/{path}").into(), path.as_ref(), load());
    }
    let layout = live
        .and_then(|mut l| l.initial())
        .unwrap_or_else(|| BAKED.clone());
    let mut ids = BTreeMap::new();
    let forest = layout.0.values().filter(|p| p.outside()).count();
    let room = layout
        .0
        .values()
        .filter(|p| !p.outside() && p.geometry.is_none())
        .count();
    commands.insert_resource(scene::Loading::new(room, forest + 1));
    crate::water::load(&mut commands, &server);
    for (name, p) in &layout.0 {
        ids.insert(name, add(&mut commands, &server, p));
    }
    for (name, p) in &layout.0 {
        if let Some(parent) = &p.parent {
            commands.entity(ids[name]).insert(ChildOf(ids[parent]));
        }
    }
    commands.insert_resource(layout);
}

// Validate the whole document before touching a single live object. Preserve
// the state of anything the artist did not change, even during a drag.
pub(crate) fn reload(
    mut commands: Commands,
    (server, ready): (Res<AssetServer>, Option<Res<scene::Bulb>>),
    (time, keys): (Res<Time<Real>>, Res<ButtonInput<KeyCode>>),
    (mut live, mut current): (ResMut<Live>, ResMut<Layout>),
    objects: Query<(Entity, &Object, &Children, Option<&ChildOf>), Without<crate::library::Book>>,
    visuals: Query<(), With<Visual>>,
    boards: Query<(), (With<Body>, Without<Object>)>,
) {
    let force = keys.just_pressed(KeyCode::F5);
    if ready.is_none() {
        return;
    }
    let Some((next, reset)) = live.poll(force, time.elapsed()) else {
        return;
    };
    let ids: BTreeMap<_, _> = objects
        .iter()
        .map(|(e, id, _, _)| (id.0.as_str(), e))
        .collect();
    let mut obsolete = Vec::new();
    for (entity, id, children, support) in &objects {
        let Some(p) = next.0.get(&id.0) else {
            obsolete.push(entity);
            continue;
        };
        let prev = &current.0[&id.0];
        // A carried item might have been placed on a modded desk since
        // loading. Restore its original support before removing the desk.
        let losing_support = support.is_some_and(|parent| {
            objects
                .get(parent.parent())
                .is_ok_and(|(_, name, _, _)| !next.0.contains_key(&name.0))
        });
        if !reset && p == prev && !losing_support {
            continue;
        }
        commands
            .entity(entity)
            .remove::<crate::handling::Motion>()
            .insert(p.pose());
        if let Some(parent) = &p.parent {
            commands
                .entity(entity)
                .insert(ChildOf(ids[parent.as_str()]));
        } else if support.is_some() {
            commands.entity(entity).remove::<ChildOf>();
        }
        if let Some(body) = p.interaction_body() {
            commands.entity(entity).insert(body);
        } else if prev.body.is_some() {
            commands.entity(entity).remove::<Body>();
        }
        if let Some(leaf) = crate::home::Leaf::from_part(&p.id, p.pose()) {
            commands.entity(entity).insert(leaf);
        }
        if p.id == "sandals" {
            commands.entity(entity).insert(scene::Sandals);
        }
        if p.model != prev.model || p.scale != prev.scale || p.geometry != prev.geometry {
            let mut pieces = p.boards();
            for child in children.iter() {
                if boards.contains(child) {
                    if let Some(piece) = pieces.next() {
                        commands.entity(child).insert(piece);
                    } else {
                        commands.entity(child).despawn();
                    }
                }
                if visuals.contains(child) {
                    commands.entity(child).despawn();
                }
            }
            for (b, t) in pieces {
                commands.spawn((ChildOf(entity), b, t));
            }
            visual(&mut commands, &server, entity, p);
        }
    }
    for (name, p) in &next.0 {
        if !ids.contains_key(name.as_str()) {
            let id = add(&mut commands, &server, p);
            if let Some(parent) = &p.parent {
                commands.entity(id).insert(ChildOf(ids[parent.as_str()]));
            }
        }
    }
    for entity in obsolete {
        commands.entity(entity).despawn();
    }
    *current = next;
}
