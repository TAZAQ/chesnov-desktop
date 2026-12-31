import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings as scene, view_transformations::frag_coord_to_ndc};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var reflection_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> brightness: f32;

@group(constants::MATERIAL_BIND_GROUP) @binding(3) var bathymetry: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var bed_sampler: sampler;

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let p = input.world_position.xyz;
    let eye = normalize(scene::view.world_position - p);
    let time = scene::globals.time;
    let ripple = sin(dot(p.xz,vec2f(1.7,7.4)) + time*1.6 + sin(p.x*3.1)) +
                 0.42*sin(dot(p.xz,vec2f(-4.2,17.1)) - time*2.7);
    let slope = vec2f(sin(dot(p.xz,vec2f(6.7,3.8))+time), ripple);
    let uv = 0.5 + (0.5 / 1.04) * frag_coord_to_ndc(input.position).xy;
    // The plane's v runs south while the baked map runs north.
    let depth = 2.0 * textureSample(bathymetry, bed_sampler, vec2f(input.uv.x, 1.0-input.uv.y)).r;
    let angle = clamp(eye.y, 0., 1.);
    // A pixel by the opposite bank can span several metres. Keep the
    // filter footprint on the water side instead of pulling sky over land.
    let far = 1.0 - smoothstep(0.016,0.096,angle);
    let shore = 1.0 - smoothstep(0.0,0.68 + fwidth(depth),depth);
    let amplitude = (1.0 - 0.96 * shore) * (1.0 - 0.76 * far);
    let waves = slope * vec2f(0.00115,0.0033) * amplitude;
    let inset = vec2f(0.0, 0.6 * far * shore / f32(textureDimensions(reflection).y));
    let reflected = textureSample(reflection,reflection_sampler,uv+waves-inset).rgb;
    let grazing = 1. - angle;
    let fresnel = 0.225 + 0.645 * grazing * grazing * grazing;
    // The shallows follow both headlands. At a grazing angle the optical
    // path through water is longer and less of the sand remains visible.
    let distance = depth / max(0.38,angle);
    let grain = sin(dot(p.xz,vec2f(7.7,4.2)) + ripple*0.25) * sin(dot(p.xz,vec2f(-3.2,9.1)));
    let sand = mix(vec3f(0.224,0.169,0.102),vec3f(0.029,0.059,0.031),far) * (1.0 + 0.09 * grain);
    let shallows = mix(sand, vec3f(0.037,0.096,0.084), smoothstep(0.,0.6,distance));
    let bed = mix(shallows,vec3f(0.011,0.025,0.034),smoothstep(0.19,1.9,distance));
    let color = mix(bed*brightness*scene::view.exposure, reflected*vec3f(0.72,0.80,0.85), fresnel);
    return vec4f(color,1.);
}
