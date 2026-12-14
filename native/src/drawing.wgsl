struct Drawing {
    view_from_world: mat4x4<f32>,
    projection: vec4<f32>,
    light: vec4<f32>,
    effects: vec4<f32>,
    paper: vec4<f32>,
}
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var<uniform> settings: Drawing;

// Bevy uses reverse Z. Return positive metres along the camera axis.
fn metres(p:vec2<i32>)->f32 {
    let z=textureLoad(depth,p,0);
    let proj=settings.projection;
    if proj.y>0.0 {return mix(proj.y,proj.x,z);}
    return proj.x/max(z,0.0000001);
}
fn normal_at(p:vec2<i32>)->vec3<f32>{
    return (settings.view_from_world*vec4(textureLoad(normals,p,0).xyz*2.0-1.0,0.0)).xyz;
}
@fragment
fn fragment(@builtin(position) pixel:vec4<f32>)->@location(0) vec4<f32>{
    let p=vec2<i32>(pixel.xy);
    let base=textureLoad(source,p,0);
    if textureLoad(depth,p,0)==0.0 {return base;}
    let size=vec2<i32>(textureDimensions(depth));
    let proj=settings.projection;
    let z=metres(p);
    let perspective=proj.y==0.0;
    let unit=proj.z/f32(size.y);
    let pitch=unit*select(1.0,z,perspective);
    let flip=vec2(1.0,-1.0);
    let ray=(pixel.xy-vec2<f32>(size)*0.5)*flip*unit*select(0.0,1.0,perspective);
    let n=normal_at(p);
    let fx=settings.effects;
    if all(fx==vec4(0.0)) && settings.light.w==0.0 {return base;}
    var ink=0.0;
    var ao=0.0;
    var shadow=0.0;
    var axis=vec2(1.0,0.0);
    // Plane-relative depth avoids contour bands across sloping sites.
    for(var i=0;i<4;i++){
        let q=clamp(p+vec2<i32>(axis),vec2(0),size-1);
        let dz=metres(q)-z;
        let delta=vec3(axis*flip*pitch+ray*dz,-dz);
        let edge=abs(dot(delta,n))/pitch;
        let crease=1.0-dot(n,normal_at(q));
        ink=max(ink,max(smoothstep(0.7,3.0,edge),smoothstep(0.35,0.95,crease)*0.8));
        axis=vec2(-axis.y,axis.x);
    }
    // A deterministic spiral keeps flat surfaces quiet while orbiting.
    let radius=clamp(2.4/pitch,3.0,29.0);
    var spiral=vec2(1.0,0.0);
    for(var i=0;i<i32(fx.w);i++){
        let offset=round(spiral*(1.0+radius*(f32(i)+0.5)/fx.w));
        spiral=mat2x2<f32>(vec2(-0.73737,0.67549),vec2(-0.67549,-0.73737))*spiral;
        let q=p+vec2<i32>(offset);
        if any(q<vec2(0))||any(q>=size){continue;}
        let d=metres(q);
        let v=vec3(offset*flip*unit*select(1.0,d,perspective)+ray*(d-z),z-d);
        let r=max(length(v),0.001);
        ao+=max(dot(n,v)/r-0.09,0.0)*(1.0-smoothstep(0.0,3.4,r));
    }
    let sun=settings.light.xyz;
    if settings.light.w>0.0 && dot(n,sun)>0.08 && pitch<0.7 {
        for(var i=1;i<=8;i++){
            let t=f32(i)*clamp(pitch*1.5,0.055,0.25);
            let d=z-sun.z*t;
            if d<0.01{break;}
            let step_px=(sun.xy+ray*sun.z)*t/(unit*select(1.0,d,perspective));
            let q=p+vec2<i32>(round(step_px*flip));
            if any(q<vec2(0))||any(q>=size){break;}
            let gap=d-metres(q);
            if gap>max(0.025,pitch*0.9) && gap<0.6 {
                shadow=(1.0-f32(i)/9.0)*settings.light.w;
                break;
            }
        }
    }
    let shade=clamp(ao*fx.y*2.6/max(fx.w,1.0)+shadow,0.0,0.65);
    let rgb=base.rgb*(1.0-shade*vec3(1.0,0.96,0.87));
    let outlined=mix(rgb,rgb*vec3(0.14,0.18,0.28),ink*fx.x);
    let haze=fx.z*smoothstep(-0.12,0.85,(z-proj.w)/settings.paper.w);
    return vec4(mix(outlined,settings.paper.rgb,haze),base.a);
}
