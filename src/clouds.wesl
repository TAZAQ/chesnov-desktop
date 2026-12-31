import bevy_render::view::View;

// SkyboxPlugin supplies the same tile and wind clock to both views.
struct Sky {
    brightness: f32,
    transform: mat4x4f,
}

@group(0) @binding(0) var panorama: texture_cube<f32>;
@group(0) @binding(1) var sky_sampler: sampler;
@group(0) @binding(2) var<uniform> view: View;
@group(0) @binding(3) var<uniform> sky: Sky;

struct Ray {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
}

@vertex
fn skybox_vertex(@builtin(vertex_index) i: u32) -> Ray {
    let corner = vec2f(f32(i & 1u), f32(i >> 1u)) * 4.0 - vec2f(1.0);
    // Interpolate an unnormalised world ray across one full-screen triangle.
    // Projection depth is oblique in the reflection, so ignore the homogeneous w.
    let eye = view.view_from_clip * vec4f(corner, 1.0, 1.0);
    let world = view.world_from_view * vec4f(eye.xyz, 0.0);
    return Ray(vec4f(corner, 0.0, 1.0), world.xyz);
}

// The existing skybox binding requires a cube. Its +X face contains a pair
// of periodic cover/light maps, each with a duplicate row and column.
fn clouds(uv: vec2f) -> vec4f {
    let pos = (fract(uv) * 2.0 - 1.0) * (1024.0 / 1025.0);
    return textureSampleLevel(panorama, sky_sampler, vec3f(1.0, -pos.y, -pos.x), 0.0);
}

// March a shallow layer of cumulus. Sample in world space so the mirror
// sees the same evolving volumes, even at a different viewport resolution.
fn cumulus(plane: vec2f, drift: vec2f, sun: vec3f, edge: f32, base: vec3f, lit: vec3f) -> vec4f {
    var light = vec3f(0.0);
    var trans = 1.0;
    for (var i = 0; i < 12; i += 1) {
        let h = (f32(i) + 0.5) / 12.0;
        let pos = plane * (0.945 + 0.132 * h) + drift;
        let cover = clouds(pos).rg;
        let turbulent = clouds(3.0*pos + vec2f(0.21, h*0.032));
        let erosion = 0.22 * turbulent.r + 0.17 * turbulent.b;
        let edge_dist = abs(h * 2.0 - 0.8);
        let shape = 0.09 + 0.56 * edge_dist * edge_dist * edge_dist;
        let density = smoothstep(0.0, 0.65, cover.x - erosion - shape);
        if density == 0.0 {
            continue;
        }
        let shadow = clouds(pos + sun.xz * (0.029 * (1.0-h))).r;
        let illumination = (0.28 + 0.72*h) * (1.0 - 0.78*shadow) * (0.43 + cover.y);
        let rim = edge * (0.21 + 0.84 * (1.0-density)) * (1.0 - 0.65 * shadow);
        let tint = mix(base, lit, illumination) + lit * rim;
        let opacity = 1.0 - exp(-0.74*density);
        light += tint * trans * opacity;
        trans *= 1.0 - opacity;
    }
    return vec4f(light, trans);
}

fn stars(d: vec3f) -> f32 {
    let grid = d.xz * (350.0 / (0.66 + d.y));
    let cell = floor(grid);
    let id = fract(vec3f(cell.xyx) * vec3f(0.1031, 0.1030, 0.0973));
    let seed = id + dot(id, id.yzx + 33.33);
    let rand = fract((seed.x + seed.y) * seed.z);
    let delta = fract(grid) - vec2f(0.5);
    return smoothstep(0.987, 1.0, rand) * exp(-130.0 * dot(delta, delta));
}

@fragment
fn skybox_fragment(ray: Ray) -> @location(0) vec4f {
    if sky.brightness == 0.0 {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    let d = normalize(ray.world);
    let altitude = max(d.y, 0.0);
    let sun = sky.transform[1].xyz;
    // Undo the shortest arc from Y to the sun to recover the wind clock.
    let z = sky.transform[2].xyz;
    let axis = z - (sun + vec3f(0.0,1.0,0.0)) * (z.y / (1.0 + sun.y));
    let phase = atan2(axis.x, axis.z) / 6.2831853;
    let level = sky.brightness / max(view.exposure, 0.0000001);
    let night = level < 300.0;
    let amber = level < 1800.0 && !night;
    let radius = length(d - sun);
    let aureole = exp(-radius*3.1);
    let haze = smoothstep(0.012, 0.165, altitude);
    let plane = d.xz * (0.178 / (altitude + 0.17));
    let high = clouds(plane * vec2f(0.92,1.31) + vec2f(phase, 0.0)).ba;
    var zenith = vec3f(0.023,0.146,0.461);
    var horizon = vec3f(0.45,0.663,0.825);
    var direct = vec3f(1.0,0.922,0.776);
    var shade = vec3f(0.123,0.178,0.259);
    var lit = vec3f(1.64,1.68,1.74);
    if night {
        zenith = vec3f(0.011,0.045,0.16);
        horizon = vec3f(0.21,0.34,0.58);
        direct = vec3f(0.53,0.76,1.0);
        shade = vec3f(0.043,0.077,0.14);
        lit = vec3f(0.22,0.36,0.65);
    } else if amber {
        let sunset = level > 1400.0;
        zenith = vec3f(0.024,0.069,0.196);
        horizon = select(vec3f(1.18,0.553,0.467), vec3f(1.48,0.476,0.125), sunset);
        horizon *= 0.54 + aureole;
        direct = select(vec3f(1.0,0.59,0.37), vec3f(1.0,0.428,0.13), sunset);
        shade = vec3f(0.125,0.088,0.132);
        lit = vec3f(0.28,0.167,0.196) + direct * (0.36 + 2.32 * aureole);
    }
    let air = mix(zenith, horizon, exp(-altitude * select(6.7,4.7,amber)));
    let glow = select(0.3, 2.65, amber) * aureole + 2.95 * exp(-23.0 * radius);
    var rgb = air + direct * glow;
    if night {
        rgb += vec3f(stars(d) * haze * 9.0);
    }
    let cirrus = mix(shade, lit, high.y);
    rgb = mix(rgb, cirrus + 0.65*glow*direct, high.x * haze * 0.32);
    let disk = 1.0 - smoothstep(0.0065, 0.0095, radius);
    rgb += direct * disk * select(95.0,20.0,night);
    if haze == 0.0 {
        return vec4f(rgb * sky.brightness, 1.0);
    }
    let cloud = cumulus(plane, vec2f(3.0 * phase, 0.0), sun, 1.75*aureole, shade, lit);
    rgb = mix(rgb, cloud.rgb + cloud.a * rgb, haze);
    return vec4f(rgb * sky.brightness, 1.0);
}
