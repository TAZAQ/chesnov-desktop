import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings as scene};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var reflection_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> brightness: f32;

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let p = input.world_position.xyz;
    let eye = normalize(scene::view.world_position - p);
    let time = scene::globals.time;
    let ripple = sin(dot(p.xz,vec2f(1.7,7.4)) + time*1.6 + sin(p.x*3.1)) +
                 0.42*sin(dot(p.xz,vec2f(-4.2,17.1)) - time*2.7);
    let slope = vec2f(sin(dot(p.xz,vec2f(6.7,3.8))+time), ripple);
    let clip = scene::view.clip_from_world * vec4f(p,1.);
    let uv = 0.5 + 0.5 * (clip.xy / clip.w) / 1.04;
    let waves = slope * vec2f(0.00115,0.0033) * (0.25 + 0.75*smoothstep(0.15,3.5,-p.z-49.25));
    let reflected = textureSample(reflection,reflection_sampler,uv+waves).rgb;
    let fresnel = 0.225 + 0.645*pow(1.-clamp(eye.y,0.,1.), 3.);
    let depth = smoothstep(0., 2.6, -p.z-49.25);
    let bed = mix(vec3f(0.092,0.097,0.065),vec3f(0.011,0.025,0.034),depth);
    let color = mix(bed*brightness*scene::view.exposure, reflected*vec3f(0.72,0.80,0.85), fresnel);
    return vec4f(color,1.);
}
