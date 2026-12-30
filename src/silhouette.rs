//! Keep the scans in the camera layer. Share a cheaper depth-only
//! silhouette across instances and across the sun, pendant and desk light.
use bevy::{
    camera::visibility::RenderLayers,
    gltf::GltfMaterialName,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
    world_serialization::WorldInstanceReady,
};

const SHADOW: usize = 1;

pub fn lights() -> RenderLayers {
    RenderLayers::default().with(SHADOW)
}

// Cluster nearby vertices once per source mesh, retaining the original
// winding. Cutouts, foliage, thin walls and moving objects use their own mesh.
fn silhouette(mesh: &Mesh) -> Option<Mesh> {
    let VertexAttributeValues::Float32x3(src) =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
    else {
        return None;
    };
    let faces = mesh.try_indices().ok()?;
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList || faces.len() < 6000 {
        return None;
    }
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &p in src {
        lo = lo.min(p.into());
        hi = hi.max(p.into());
    }
    let scale = Vec3::splat(20.) / (hi - lo).max(Vec3::splat(1e-6));
    let mut cells = std::collections::HashMap::new();
    let mut clusters = Vec::<(Vec3, f32)>::new();
    let mut remap = Vec::with_capacity(src.len());
    for &p in src {
        let v = Vec3::from_array(p);
        let id = *cells
            .entry(((v - lo) * scale).as_ivec3())
            .or_insert_with(|| {
                clusters.push((Vec3::ZERO, 0.));
                (clusters.len() - 1) as u32
            });
        let (sum, n) = &mut clusters[id as usize];
        *sum += v;
        *n += 1.;
        remap.push(id);
    }
    let mut out = Vec::new();
    let mut indices = faces.iter().map(|i| remap[i]);
    while let (Some(a), Some(b), Some(c)) = (indices.next(), indices.next(), indices.next()) {
        if a != b && b != c && a != c {
            out.extend([a, b, c])
        }
    }
    if out.is_empty() || out.len() * 2 > faces.len() {
        return None;
    }
    let vertices: Vec<_> = clusters
        .into_iter()
        .map(|(p, n)| (p / n).to_array())
        .collect();
    Some(
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vertices)
            .with_inserted_indices(Indices::U32(out))
            .with_computed_smooth_normals(),
    )
}

// The ceiling cup and cable share a metal primitive in the scan. Separate
// their faces once so the cable pivots without rotating the ceiling cup.
#[derive(Component)]
pub(crate) struct CeilingCup;

fn mounting(mesh: &Mesh) -> Option<(Mesh, Mesh)> {
    let VertexAttributeValues::Float32x3(xyz) =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?
    else {
        return None;
    };
    let mut hanging = Vec::new();
    let mut fixed = Vec::new();
    let indices: Vec<_> = mesh.indices()?.iter().collect();
    for face in indices.as_chunks::<3>().0 {
        let dst = if face.iter().all(|&i| xyz[i][1] >= 1.12) {
            &mut fixed
        } else {
            &mut hanging
        };
        dst.extend(face.map(|i| i as u32));
    }
    if fixed.is_empty() || hanging.is_empty() {
        return None;
    }
    let piece = |faces| mesh.clone().with_inserted_indices(Indices::U32(faces));
    Some((piece(hanging), piece(fixed)))
}

pub fn prepare(
    event: On<WorldInstanceReady>,
    children: Query<&Children>,
    mut commands: Commands,
    objects: Query<(
        &Mesh3d,
        &GltfMaterialName,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let mut shared = std::collections::HashMap::new();
    for entity in children.iter_descendants(event.entity) {
        let Ok((source, name, material)) = objects.get(entity) else {
            continue;
        };
        if name.0 == "modern_ceiling_lamp_01"
            && let Some((moving, fixed)) = meshes.get(&source.0).and_then(mounting)
        {
            commands
                .entity(entity)
                .insert(Mesh3d(meshes.add(moving)))
                .with_child((
                    CeilingCup,
                    Mesh3d(meshes.add(fixed)),
                    material.clone(),
                    NotShadowCaster,
                ));
            continue;
        }
        if !matches!(
            name.0.as_str(),
            "rock_moss_set_01"
                | "tree_stump_02"
                | "potted_plant_01_pot"
                | "potted_plant_02_pot"
                | "ceramic_vase_03"
                | "book_encyclopedia_set_01_cover"
                | "book_encyclopedia_set_01_paper"
        ) {
            continue;
        }
        let shape = shared.entry(source.0.id()).or_insert_with(|| {
            let proxy = silhouette(meshes.get(&source.0)?)?;
            Some(meshes.add(proxy))
        });
        if let Some(mesh) = shape {
            commands.entity(entity).insert(NotShadowCaster).with_child((
                Mesh3d(mesh.clone()),
                MeshMaterial3d::<StandardMaterial>::default(),
                RenderLayers::layer(SHADOW),
            ));
        }
    }
}
