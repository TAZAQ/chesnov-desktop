use bevy::{
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};

#[derive(Asset, AsBindGroup, Reflect, Clone, Default, Debug)]
pub struct Breeze {}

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

// Only a change of state swaps materials. Still air uses Bevy's stock shader,
// so the baseline pays no vertex-animation cost.
#[derive(Component)]
pub struct Plant {
    pub still: Handle<StandardMaterial>,
    pub moving: Handle<Moving>,
}

pub fn switch(
    mut commands: Commands,
    walk: Res<crate::Walk>,
    plants: Query<(Entity, &Plant)>,
    ready: Option<Res<crate::scene::ForestReady>>,
    mut disabled: Local<bool>,
) {
    let calm = !walk.wind;
    if ready.is_none() || *disabled == calm {
        return;
    }
    *disabled = calm;
    for (entity, plant) in &plants {
        if walk.wind {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(plant.moving.clone()));
        } else {
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<Moving>>()
                .insert(MeshMaterial3d(plant.still.clone()));
        }
    }
}
