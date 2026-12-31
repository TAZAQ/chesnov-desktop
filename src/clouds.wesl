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
    let pos = (fract(uv) * 2.0 - 1.0) * (512.0 / 513.0);
    return textureSampleLevel(panorama, sky_sampler, vec3f(1.0, -pos.y, -pos.x), 0.0);
}

@fragment
fn skybox_fragment(ray: Ray) -> @location(0) vec4f {
    let d = normalize(ray.world);
    let altitude = max(d.y, 0.0);
    // Ease the horizon to keep distant clouds from collapsing into stripes.
    // Wind translates both layers on a single world axis. Integer tile
    // counts keep both layers continuous across the phase wrap.
    let phase = atan2(sky.transform[2].x, sky.transform[2].z) / 6.2831853;
    let plane = d.xz * (0.183 / (altitude + 0.15));
    let high = clouds(plane + vec2f(phase, 0.0)).ba;
    let low = clouds(plane + vec2f(3.0 * phase, 0.0)).rg;

    let clear = mix(vec3f(0.255, 0.421, 0.61), vec3f(0.042, 0.207, 0.615), sqrt(altitude));
    let haze = smoothstep(0.02, 0.155, altitude);
    let cirrus = mix(vec3f(0.35, 0.47, 0.65), vec3f(0.89, 0.94, 1.0), high.y);
    let cumulus = mix(vec3f(0.14, 0.192, 0.277), vec3f(1.06, 1.08, 1.12), low.y * low.y);
    let air = mix(clear, cirrus, high.x * haze);
    var rgb = mix(air, cumulus, smoothstep(0.09, 0.94, low.x) * haze);
    // Match the room's HDR environment presets. Both cameras share the phase,
    // tint and exposure, including immediately after a light change.
    if sky.brightness < 300.0 * view.exposure {
        rgb *= vec3f(0.32, 0.57, 1.0);
    } else if sky.brightness < 1800.0 * view.exposure {
        let blush = mix(vec3f(1.52, 0.88, 0.58), vec3f(1.0, 0.83, 0.69), smoothstep(0.0, 0.44, altitude));
        rgb *= blush;
    }
    return vec4f(rgb * sky.brightness, 1.0);
}
