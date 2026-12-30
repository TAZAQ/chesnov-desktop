// The stationary leaves and the front/back of a turning sheet use the same
// spine. The outside edge bows ahead of the corners as the paper flexes.
@group(1) @binding(0) var<uniform> motion: vec4<f32>;
@group(1) @binding(1) var left_page: texture_2d<f32>;
@group(1) @binding(2) var paper_sampler: sampler;
@group(1) @binding(3) var right_page: texture_2d<f32>;
@group(1) @binding(4) var front: texture_2d<f32>;
@group(1) @binding(5) var reverse_page: texture_2d<f32>;

fn page_color(tex: texture_2d<f32>, uv: vec2<f32>) -> vec3<f32> {
    return textureSampleLevel(tex, paper_sampler, clamp(uv,vec2<f32>(0.0),vec2<f32>(1.0)),0.0).rgb;
}

@fragment
fn fragment(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let pi=3.14159265;
    let phase=motion.x;
    let turning=phase<1.0;
    let blank=u32(motion.w);
    let opening=motion.z>0.5;
    let opacity=select(1.0,clamp(motion.z-1.0,0.0,1.0),opening);
    let flex=sin(phase*pi);
    let angle=phase*pi;
    let c=cos(angle);
    let shift=select(0.0,0.5*(1.0-smoothstep(0.2,1.0,phase)),opening);
    let p=vec2<f32>((uv.x-0.5)*2.088+shift,(uv.y-0.5)*1.08);
    let x=abs(p.x);
    let side=select(-1.0,1.0,p.x>=0.0);
    let bow=0.007*sin(x*pi)+0.004*min(x*5.0,1.0);
    let h=0.5+bow;
    let y=p.y/(2.0*h)+0.5;
    let extent=c+flex*(0.085-0.28*p.y*p.y);
    let reach=max(0.0001,abs(extent));
    let local=x/reach;
    let arc=sin(clamp(local,0.0,1.0)*pi);
    let sheet_h=h+flex*(0.019*arc+0.009*min(local,1.0));

    // Measure coverage in screen pixels before branching. The printed texture
    // stays at its original resolution, including next to the gutter.
    let outside=max(x-1.0,(abs(p.y)-h)*1.45);
    let px=max(0.000001,fwidth(outside));
    let aa=0.90*px;
    let wing=select(-1.0,1.0,extent*motion.y>=0.0);
    let sheet_distance=max(x-reach,(abs(p.y)-sheet_h)*1.45);
    let sheet_aa=max(0.000001,0.90*fwidth(sheet_distance));
    let sheet=select(0.0,1.0-smoothstep(-sheet_aa,sheet_aa,sheet_distance),turning && side==wing);
    let left_limit=select(0.0,reach,wing<0.0);
    let under=select(1.0,smoothstep(-aa,aa,p.x+left_limit),opening);
    let board=under*(1.0-smoothstep(0.018-aa,0.018+aa,outside));
    let shadow_distance=max(x-1.018,(abs(p.y-0.012)-h)*1.45-0.018);
    let shadow=under*0.55*exp(-max(shadow_distance,0.0)*115.0);
    var rgb=vec3<f32>(0.0);
    var alpha=board+(1.0-board)*shadow;
    if(board>0.0 && sheet<1.0) {
        let paper=1.0-smoothstep(-aa,aa,outside);
        if(paper>0.0) {
            let st=vec2<f32>(select(1.0-x,x,side>0.0),y);
            rgb=select(page_color(left_page,st),page_color(right_page,st),side>0.0);
            if((blank & select(1u,2u,side>0.0))!=0u) {
                rgb=vec3<f32>(0.92,0.93,0.90);
            }
            let crease=0.37*exp(-x*34.0)+0.13*exp(-x*8.0);
            let shade=select(0.0,0.33*flex*exp(-abs(x-reach)*11.0),side==wing);
            rgb*=(1.0-crease-shade)*(1.0-0.026*x+0.018*sin(pi*x));
        }
        if(paper<1.0) {
            // Fade fine grooves as their pitch approaches two pixels.
            let grain=cos(2.0*pi*outside*380.0)*(1.0-smoothstep(0.20,0.50,px*380.0));
            let edge=vec3<f32>(0.80,0.78,0.73)*(0.86-0.12*smoothstep(0.0,0.012,outside)+0.055*grain);
            let cloth=vec3<f32>(0.026,0.094,0.088)*(0.73+0.37*smoothstep(0.0,0.0025,abs(outside-0.016)));
            let layers=mix(edge,cloth,smoothstep(0.012-aa,0.012+aa,outside));
            rgb=mix(layers,rgb,paper);
        }
        rgb*=board;
    }
    if(sheet>0.0) {
        let u=clamp(local+flex*arc*0.042,0.0,1.0);
        let st=vec2<f32>(select(1.0-u,u,wing>0.0),p.y/(2.0*sheet_h)+0.5);
        let first=extent>0.0;
        // Same front board as the physical volume, in its 1024 x 512 binding atlas.
        let face=select(st,vec2<f32>((112.5+399.0*st.x)/1024.0,st.y),opening);
        var leaf=select(page_color(reverse_page,st),page_color(front,face),first);
        if((blank & select(8u,4u,first))!=0u) {leaf=vec3<f32>(0.92,0.93,0.90);}
        let sheen=0.86+0.13*arc+0.10*cos(pi*local+angle);
        leaf*=mix(1.0,sheen,flex)*(1.0-0.24*exp(-x*16.0));
        rgb=mix(rgb,leaf,sheet);
        alpha=mix(alpha,1.0,sheet);
    }
    // Composite the paper, binding and shadow once before Bevy's alpha blend.
    return vec4<f32>(rgb*vec3<f32>(1.0,0.996,0.981)/max(alpha,0.000001),opacity*alpha);
}
