// The same displacement feeds the surface, shadow, depth and motion passes.
import bevy_pbr::render::{mesh_functions, view_transformations::position_world_to_clip};
import bevy_render::globals::Globals;
@if(PREPASS_PIPELINE)
import bevy_pbr::prepass::io;
@else
import bevy_pbr::render::forward_io as io;

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> clock: Globals;
@else
@group(0) @binding(11) var<uniform> clock: Globals;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: u32;

// All frequencies repeat over Bevy's one-hour clock. UV1 stores bend and
// flutter amplitudes in metres. Roots, rocks and building geometry stay fixed.
fn bend(p: vec3f, flex: vec2f, time: f32) -> vec4f {
    if wind == 0u {
        return vec4f(p, 1.0);
    }
    let a = time * 6.283185307 / 3600.0;
    let wave = dot(p.xz, vec2f(0.54, 0.29));
    let gust = 0.76 + 0.24 * sin(341.0 * a - 0.37 * wave);
    let sweep = sin(737.0 * a - wave + 0.12 * p.y);
    let ripple = sin(1489.0 * a + dot(p.xz, vec2f(-0.88, 0.48)));
    let tip = sin(3089.0 * a + dot(p, vec3f(-2.44, 1.8, -1.32)));
    let slow = flex.x * (0.24 + 0.64 * sweep + 0.19 * ripple);
    let fast = flex.y * (0.64 * tip + 0.36 * ripple);
    let sway = 0.30 * gust * vec3f(slow + fast, -0.14 * abs(slow) + 0.42 * fast, 0.32 * slow - 0.55 * fast);
    return vec4f(p + sway, 1.0);
}

@vertex
fn vertex(input: io::Vertex) -> io::VertexOutput {
    var out: io::VertexOutput;
    let v = io::decompress_vertex(input, input.instance_index);
    let model = mesh_functions::get_world_from_local(input.instance_index);
    let rest = mesh_functions::mesh_position_local_to_world(model, vec4f(v.position, 1.0));
    out.world_position = bend(rest.xyz, v.uv_b, clock.time);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.uv = v.uv;
    out.uv_b = v.uv_b;
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
        out.unclipped_depth = out.position.z;
        out.position.z = min(out.position.z, 1.0);
    }
    @if(VERTEX_NORMALS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, input.instance_index);
    @if(VERTEX_TANGENTS && (!PREPASS_PIPELINE || NORMAL_PREPASS_OR_DEFERRED_PREPASS))
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(model, v.tangent, input.instance_index);
    @if(VERTEX_COLORS)
    out.color = v.color;
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = input.instance_index;
    @if(PREPASS_PIPELINE && MOTION_VECTOR_PREPASS)
    out.previous_world_position = bend(rest.xyz, v.uv_b, clock.time - clock.delta_time);
    return out;
}
