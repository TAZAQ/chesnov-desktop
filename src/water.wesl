import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings as scene};
@if(DEPTH_PREPASS)
import bevy_pbr::prepass::utils::prepass_depth;

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var reflection_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> weather: vec2f;

@group(constants::MATERIAL_BIND_GROUP) @binding(3) var bathymetry: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var bed_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var<uniform> lake_y: f32;

// Break up the crests with a travelling gust. Frequencies are whole cycles per
// hour, so Bevy wrapping its clock does not jump the pattern on the water.
fn surface_gradient(xz: vec2f, pixel: f32, basin: f32) -> vec2f {
    let time = scene::globals.time * (6.283185307 / 3600.0);
    let crosswind = sin(dot(xz,vec2f(-0.31,0.47)) - time*174.0);
    let gust = sin(dot(xz,vec2f(0.58,0.27)) - time*323.0 + crosswind);
    let eddy = sin(dot(xz,vec2f(1.95,-1.27)) + crosswind - time*647.0);
    let q = xz + vec2f(0.26,-0.28)*gust + vec2f(-0.37,-0.12)*crosswind + vec2f(0.21,0.24)*eddy;
    let broad = cos(vec3f(2.3,-1.7,4.35)*q.x + vec3f(3.55,5.63,-0.92)*q.y
                    - vec3f(808.0,1023.0,931.0)*time);
    var tilt = vec2f(dot(broad,vec3f(0.39,-0.16,0.38)),dot(broad,vec3f(0.58,0.55,-0.08)));
    let gust_height = smoothstep(0.0,1.0,weather.y);
    if pixel < 0.19 && gust_height > 0.0 {
        let short = cos(vec3f(11.25,8.29,-7.16)*xz.x + vec3f(2.48,15.46,21.3)*xz.y
                        + broad*0.72 - vec3f(1717.0,2331.0,2643.0)*time);
        let fine = vec2f(dot(short,vec3f(0.48,0.19,-0.12)),dot(short,vec3f(0.12,0.37,0.36)));
        tilt += fine * gust_height * (1.0-smoothstep(0.04,0.19,pixel));
    }
    // At low viewing angles a pixel spans metres along the ray but only
    // centimetres across it. Keep long, resolved crests in the distant basin.
    let phase = vec2f(dot(xz,vec2f(1.06,0.30)), dot(xz,vec2f(-0.41,0.63)));
    let resolved = vec2f(1.0) - smoothstep(vec2f(0.5),vec2f(3.1),fwidth(phase));
    let long_wave = sin(phase-vec2f(603.0,757.0)*time) * resolved;
    let swell = vec2f(dot(long_wave,vec2f(0.29,-0.13)),dot(long_wave,vec2f(0.13,0.25)));
    return mix(tilt/(1.0+8.0*pixel*pixel),swell,basin) * (0.18 + gust_height*(0.78+0.25*gust));
}

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let p = input.world_position.xyz;
    let eye = normalize(scene::view.world_position - p);
    let pixel = length(fwidth(p.xz));
    let basin = smoothstep(48.0,94.0,-p.z);
    let slope = surface_gradient(p.xz,pixel,basin);
    // The mirror already resolved its own subpixel jitter. Project the
    // actual surface sample into its stable, vertically flipped image.
    let clip = scene::view.unjittered_clip_from_world * vec4f(p,1.0);
    let uv = 0.5 + (0.5 / 1.04) * clip.xy / clip.w;
    // The plane's v runs south while the baked map runs north.
    let depth = 2.0 * textureSample(bathymetry, bed_sampler, vec2f(input.uv.x, 1.0-input.uv.y)).r;
    let angle = clamp(eye.y, 0., 1.);
    // A pixel by the opposite bank can span several metres. Keep the
    // filter footprint on the water side instead of pulling sky over land.
    let far = 1.0 - smoothstep(0.016,0.096,angle);
    let shore = 1.0 - smoothstep(0.0,0.68 + fwidth(depth),depth);
    let amplitude = (1.0 - 0.96 * shore) * (1.0 - 0.76 * far);
    // The texture is in camera space. The wind stays fixed in world space.
    let right = scene::view.world_from_view[0].xz;
    let waves = vec2f(dot(slope,right),dot(slope,vec2f(-right.y,right.x)))
                * vec2f(0.0017,0.0045) * amplitude;
    // A mirror texel across the oblique clip plane contains sky. Depth at
    // the centre of a grazing pixel can't tell us whether the bilinear taps
    // straddle it. Reserve a filter footprint and the downward wave offset.
    let texel = 1.0 / f32(textureDimensions(reflection).y);
    let inset = vec2f(0.0,max(0.6*far*shore*texel,basin*(1.4*texel+max(0.0,waves.y))));
    let reflected = textureSample(reflection,reflection_sampler,uv+waves-inset).rgb;
    let up = normalize(vec3f(0.023*slope.x*amplitude,1.0,0.023*slope.y*amplitude));
    let grazing = 1. - clamp(dot(eye,up),0.0,1.0);
    // At the horizon the mirror already contains the far bank's fog.
    // Let reflectance approach one, without tinting that fog a second time.
    let grazing3 = grazing * grazing * grazing;
    let fresnel = mix((0.092 + 0.908 * grazing3) * (1.0 - 0.34 * shore * angle),1.0,basin);
    let tint = mix(vec3f(0.72,0.80,0.85),vec3f(1.0),mix(grazing3*grazing*grazing,1.0,basin));
    // The shallows follow both headlands. At a grazing angle the optical
    // path through water is longer and less of the sand remains visible.
    let distance = depth / max(0.38,angle);
    let grain = sin(dot(p.xz,vec2f(7.7,4.2)) + slope.y*0.25) * sin(dot(p.xz,vec2f(-3.2,9.1)));
    let sand = mix(vec3f(0.144,0.095,0.048),vec3f(0.029,0.059,0.031),far)
               * (1.0 + 0.09 * grain * (1.0-smoothstep(0.04,0.16,pixel)));
    let shallows = mix(sand, vec3f(0.037,0.096,0.084), smoothstep(0.,0.6,distance));
    let bed = mix(shallows,vec3f(0.011,0.025,0.034),smoothstep(0.19,1.9,distance));
    // Along the beach the deferred pass has already lit the real sand and
    // the submerged piles. Measure the path to those fragments, including
    // the slope seen at oblique angles. Reverse Z is proportional to 1/range.
    var through = 0.0;
    var reflectance = fresnel;
    @if(DEPTH_PREPASS) {
        let edge = abs(p.x+2.5);
        if depth < 0.56 && p.z > -24.0 && edge < 16.0 {
            let bottom = prepass_depth(input.position,0u);
            let path = length(scene::view.world_position-p)
                     * max(0.0,input.position.z/max(0.000001,bottom)-1.0);
            let beach = smoothstep(-24.0,-21.5,p.z) * (1.0-smoothstep(11.0,16.0,edge))
                      * (1.0-smoothstep(0.25,0.56,depth));
            through = beach * (1.0-smoothstep(0.0,0.55,path));
            reflectance *= 1.0 - beach * (1.0-smoothstep(0.0,0.075,path));
        }
    }
    let water = bed * (1.0-through) * weather.x * scene::view.exposure;
    return vec4f(mix(water,reflected*tint,reflectance),1.0-(1.0-reflectance)*through);
}

// Sample three cross sections of low mist along the view ray. Folding the
// ray at the water plane keeps the bank and its reflection in phase.
@fragment
fn bank_mist(input: VertexOutput) -> @location(0) vec4f {
    @if(DISTANCE_FOG) {
        let eye = scene::view.world_position;
        let ray = input.world_position.xyz - eye;
        let layers = vec3f(85.0,100.0,114.0);
        let t = (layers + vec3f(eye.z)) / -ray.z;
        let x = vec3f(eye.x) + t * ray.x;
        let h = abs(vec3f(eye.y - lake_y) + t * ray.y);
        let time = scene::globals.time * (6.283185307 / 3600.0);
        let wind = cos(x*vec3f(0.12,0.22,0.15) + vec3f(1.0,4.0,0.7) - vec3f(14.0,21.0,17.0)*time);
        let patches = sin(x*vec3f(0.43,0.29,0.51) + wind - vec3f(39.0,53.0,32.0)*time);
        // A common drift builds deeper pockets across all three layers.
        // Keep the shorter folds independent, moving continuously with them.
        let drift = 0.27*sin(0.154*x.y+wind.y-17.0*time) + 0.13*cos(0.324*x.y+wind.x-52.0*time);
        let height = vec3f(1.75,2.4,2.95) * (1.0+0.78*drift) + 0.44*wind + 0.2*patches;
        let r = h / height;
        // Feather each cross section to the lake width. The submerged bed
        // ends just off the bank, so using its depth as the far limit would
        // cut a sharp step through the reflected half of the same pocket.
        let lateral = abs(x + vec3f(7.5,5.5,-1.0));
        let basin = vec3f(1.0) - smoothstep(vec3f(31.0,28.0,14.0),vec3f(52.0,47.0,32.0),lateral);
        let density = basin * exp2(-r*r*1.65) * (vec3f(0.76+drift) + 0.14*patches);
        var fade = smoothstep(0.04,0.65,input.world_position.y-lake_y);
        @if(DEPTH_PREPASS) {
            // Reverse Z only excludes the nearby headlands.
            let bottom = prepass_depth(input.position,0u);
            let opaque_z = -ray.z * input.position.z/max(bottom,0.000001) - eye.z;
            fade *= smoothstep(46.0,64.0,opaque_z);
        }
        let alpha = dot(density,vec3f(0.085,0.113,0.142)) * fade;
        return vec4f(scene::fog.base_color.rgb * alpha,alpha);
    } @else {
        return vec4f(0.0);
    }
}
