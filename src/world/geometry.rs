//! A deliberately narrow mod import path. Read triangle data directly,
//! never dispatch external URIs, Bevy scenes, scripts or material names.
use bevy::{
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

#[derive(PartialEq, Debug)]
pub(super) struct Geometry {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    indices: Vec<u32>,
}

impl Geometry {
    pub(super) fn parse(bytes: &[u8]) -> Option<Self> {
        let file = gltf::Gltf::from_slice(bytes).ok()?;
        let data = file.blob.as_deref()?;
        if file.buffers().len() != 1
            || !matches!(file.buffers().next()?.source(), gltf::buffer::Source::Bin)
            || file.images().len() != 0
            || file.meshes().len() != 1
            || file.animations().len() != 0
            || file.nodes().len() != 1
            || file.nodes().next()?.transform().matrix() != Mat4::IDENTITY.to_cols_array_2d()
        {
            return None;
        }
        let mesh = file.meshes().next()?;
        if mesh.primitives().len() != 1 {
            return None;
        }
        let p = mesh.primitives().next()?;
        if p.mode() != gltf::mesh::Mode::Triangles {
            return None;
        }
        for a in file.accessors() {
            let view = a.view()?;
            if a.sparse().is_some()
                || a.count() == 0
                || a.count() > 600_000
                || view.offset().checked_add(view.length())? > data.len()
                || a.offset()
                    .checked_add((a.count() - 1).checked_mul(view.stride().unwrap_or(a.size()))?)?
                    .checked_add(a.size())?
                    > view.length()
            {
                return None;
            }
        }
        let reader = p.reader(|_| Some(data));
        let positions: Vec<_> = reader.read_positions()?.collect();
        let normals: Vec<_> = reader.read_normals()?.collect();
        let tint = p.material().pbr_metallic_roughness().base_color_factor();
        let colors: Vec<_> = reader
            .read_colors(0)
            .map(|a| a.into_rgba_f32().collect())
            .unwrap_or_else(|| vec![tint; positions.len()]);
        let indices: Vec<_> = reader
            .read_indices()
            .map(|a| a.into_u32().collect())
            .unwrap_or_else(|| (0..positions.len() as u32).collect());
        if positions.len() != normals.len()
            || positions.len() != colors.len()
            || positions.len() > 100_000
            || !indices.len().is_multiple_of(3)
            || indices.iter().any(|&i| i as usize >= positions.len())
            || positions
                .iter()
                .flatten()
                .any(|x| !x.is_finite() || x.abs() > 12.)
            || normals
                .iter()
                .any(|&n| !(0.9..=1.1).contains(&Vec3::from(n).length_squared()))
            || colors.iter().flatten().any(|x| !(0.0..=1.0).contains(x))
        {
            return None;
        }
        Some(Self {
            positions,
            normals,
            colors,
            indices,
        })
    }

    pub(super) fn mesh(&self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors.clone())
            .with_inserted_indices(Indices::U32(self.indices.clone()))
    }
}
