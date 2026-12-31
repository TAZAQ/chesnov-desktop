use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

#[derive(Asset, AsBindGroup, Reflect, Clone, Default, Debug)]
pub struct Breeze {
    #[uniform(100)]
    pub wind: u32,
}

impl MaterialExtension for Breeze {
    fn vertex_shader() -> ShaderRef {
        "embedded://breeze.wesl".into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }
    fn deferred_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }
}

pub type Moving = ExtendedMaterial<StandardMaterial, Breeze>;

// Keep the same vertex pipelines for both settings. Switching material
// types on every tree can leave the forest empty while the other set compiles.
pub fn switch(
    walk: Res<crate::Walk>,
    mut materials: ResMut<Assets<Moving>>,
    mut previous: Local<Option<bool>>,
) {
    if *previous == Some(walk.wind) {
        return;
    }
    *previous = Some(walk.wind);
    for (_, material) in materials.iter_mut() {
        material.extension.wind = u32::from(walk.wind);
    }
}
