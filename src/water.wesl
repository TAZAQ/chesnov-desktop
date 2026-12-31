import bevy_pbr::render::{forward_io::VertexOutput, mesh_view_bindings as scene, view_transformations::frag_coord_to_ndc};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var reflection: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var reflection_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var<uniform> sun: vec4f;

@group(constants::MATERIAL_BIND_GROUP) @binding(3) var bathymetry: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var bed_sampler: sampler;

// Wave packets cross at different angles. Integrate out the shortest waves
// first as the screen footprint on the water grows towards the horizon.
fn slope(p: vec2f, t: f32, width: f32) -> vec2f {
    let gust = sin(vec2f(dot(p,vec2f(0.52,0.63)),dot(p,vec2f(0.97,-0.36))) + vec2f(0.49,-0.36)*t);
    let wind = 0.64 + dot(vec2f(0.18,0.17),gust);
    // Bend the long crests with the gusts so their crossings don't form a grid.
    let swell = p + vec2f(0.43,0.36) * gust;
    let cross = p + vec2f(0.057,0.049) * sin(p.yx * vec2f(2.4,1.9) + t*0.61);
    let roll = sin(vec4f(2.7,-3.1,1.4,6.1)*swell.x + vec4f(1.3,4.7,7.2,-2.7)*swell.y
                   + vec4f(1.25,-1.95,2.25,2.08)*t);
    let waves = sin(vec4f(11.9,8.7,15.2,-9.6)*cross.x + vec4f(3.1,-13.7,8.4,20.2)*cross.y
                    + vec4f(3.35,3.8,4.25,-4.96)*t);
    let chop = sin(vec4f(22.7,36.4,-12.1,56.5)*cross.y + vec4f(26.9,12.7,46.6,22.2)*cross.x
                   + vec4f(6.6,6.9,7.35,8.1)*t + 0.64*waves);
    var n = vec2f(roll.x + 0.61*roll.w - 0.33*roll.y, roll.y + 0.84*roll.z + 0.49*roll.x);
    n += 0.75 * vec2f(waves.x+waves.z+0.6*waves.y, waves.y+waves.w+0.42*waves.x)
               * (1.0-smoothstep(0.029,0.14,width));
    n += 0.55 * vec2f(chop.x+chop.z, chop.y+chop.w) * (1.0-smoothstep(0.012,0.053,width));
    // The metre-scale swell also becomes subpixel. Fade it without a cutoff line.
    return n * (wind / (1.0 + 25.0 * width * width));
}

fn seed(cell: vec2f) -> vec2f {
    let v = fract(cell.xyx * vec3f(0.1031,0.1030,0.0973));
    let h = v + dot(v, v.yzx + 33.33);
    return fract((h.xx + h.yz)*h.zy);
}

// Ridges of refracted light gather around moving cells. Weight by local
// depth so that neither dry beach nor distant deep water is lit by them.
fn caustics(q: vec2f, t: f32) -> f32 {
    let tile = floor(q);
    let uv = fract(q);
    var first = 8.0;
    var second = 8.0;
    for (var y = -1; y <= 1; y += 1) {
        for (var x = -1; x <= 1; x += 1) {
            let neighbor = vec2f(f32(x), f32(y));
            let jitter = seed(tile + neighbor);
            let delta = neighbor - uv + 0.5 + 0.44 * sin(jitter * 6.283185 + t * 0.67);
            let r = dot(delta, delta);
            second = min(second,max(r, first));
            first = min(first,r);
        }
    }
    return exp(-16.0 * (sqrt(second)-sqrt(first)));
}

@fragment
fn fragment(input: VertexOutput) -> @location(0) vec4f {
    let p = input.world_position.xyz;
    let eye = normalize(scene::view.world_position - p);
    let t = scene::globals.time;
    let width = length(fwidth(p.xz));
    let uv = 0.5 + (0.5 / 1.04) * frag_coord_to_ndc(input.position).xy;
    // The plane's v runs south while the baked map runs north.
    let depth = 2.0 * textureSample(bathymetry, bed_sampler, vec2f(input.uv.x, 1.0-input.uv.y)).r;
    let angle = clamp(eye.y, 0.0, 1.0);
    let far = 1.0 - smoothstep(0.018,0.097,angle);
    let shore = 1.0 - smoothstep(0.0,0.55 + fwidth(depth),depth);
    let n = slope(p.xz,t,width) * (1.0 - 0.95 * shore);
    let normal = normalize(vec3f(n.x * 0.028,1.0,n.y * 0.031));
    let reflected_ray = reflect(-eye, normal);
    let grazing = 1.0 - clamp(dot(eye,normal),0.0,1.0);
    let fresnel = 0.055 + 0.885 * pow(grazing,4.2);

    // Project the lake normal onto camera axes. The guard band on the
    // reflection keeps the taps valid at the edge of an ultrawide frame.
    let across = dot(scene::view.world_from_view[0].xz, n);
    let along = dot(vec2f(-scene::view.world_from_view[0].z,scene::view.world_from_view[0].x),n);
    let bend = vec2f(0.00192*across,0.0058*along) * (1.0-0.88*far);
    let px = 1.0 / vec2f(textureDimensions(reflection));
    let coord = uv + bend - vec2f(0.0, 0.55 * far * shore * px.y);
    let blur = px * vec2f(0.62,1.34) * (1.0 - shore);
    let reflected = textureSample(reflection,reflection_sampler,coord).rgb * 0.54
                  + textureSample(reflection,reflection_sampler,coord + blur).rgb * 0.23
                  + textureSample(reflection,reflection_sampler,coord - blur).rgb * 0.23;

    // Wavelength-dependent attenuation through the shallows. Small rippled
    // caustics only appear where light reaches a visible lake bed.
    let path = depth / max(0.40, angle);
    let sand = mix(vec3f(0.217,0.164,0.089),vec3f(0.045,0.063,0.037),far);
    var details = 1.0;
    if path < 2.0 && width < 0.09 {
        let q = p.xz * 4.1 + 0.25*sin(p.zx*5.2 + t*0.52) + 0.12*n;
        let grain = seed(floor(p.xz * 193.0)).x - 0.5;
        let lace = caustics(q,t) * smoothstep(0.0,0.23,path) * smoothstep(0.11,0.68,sun.y);
        details += (0.17 * grain + lace * 0.34) * (1.0-smoothstep(0.02,0.09,width));
    }
    let bed = sand * details * exp(-vec3f(3.1,2.1,1.74)*path);
    let scattering = mix(vec3f(0.018,0.064,0.052),vec3f(0.004,0.0156,0.022),smoothstep(0.44,2.7,path));
    let water = bed + scattering * (1.0 - exp(-2.2 * path));
    let luminance = sun.w * scene::view.exposure;
    let refraction = select(water,water * vec3f(0.24,0.5,0.84),sun.w<300.0);
    // Keep reflected clouds and branches in front of the glints.
    let glitter = exp(-1750.0 * max(0.0,1.0-dot(reflected_ray,sun.xyz)));
    let sunlit = smoothstep(0.39,1.3,reflected.r / max(luminance,0.000001));
    let glint = glitter * sunlit * select(vec3f(1.0,0.52,0.18),vec3f(1.0,0.91,0.77),sun.w > 1800.0);
    let color = mix(refraction*luminance, reflected*vec3f(0.84,0.91,0.94), fresnel);
    return vec4f(color + glint*luminance*3.0,1.0);
}
