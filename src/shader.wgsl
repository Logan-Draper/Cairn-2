// One pipeline draws everything. Each quad carries a shape kind and the
// fragment stage evaluates a signed distance field for it, so edges stay
// sharp and shadows stay soft at any size. Lit shapes pick up a warm lamp
// that follows the player; interface shapes skip it.

struct Globals {
    screen: vec2<f32>,
    time: f32,
    _pad: f32,
    // xy = lamp position in pixels, z = lamp radius in pixels
    light: vec4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;

struct VIn {
    @location(0) pos: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) half: vec2<f32>,
    @location(4) prm: vec4<f32>,
};

struct VOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) half: vec2<f32>,
    @location(4) prm: vec4<f32>,
};

@vertex
fn vs(v: VIn) -> VOut {
    var o: VOut;
    let ndc = vec2<f32>(v.pos.x / g.screen.x * 2.0 - 1.0, 1.0 - v.pos.y / g.screen.y * 2.0);
    o.clip = vec4<f32>(ndc, 0.0, 1.0);
    o.world = v.pos;
    o.local = v.local;
    // Colours are authored as sRGB. The surface is sRGB, so blend in linear.
    o.color = vec4<f32>(pow(v.color.rgb, vec3<f32>(2.2)), v.color.a);
    o.half = v.half;
    o.prm = v.prm;
    return o;
}

fn sd_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let rr = min(r, min(b.x, b.y));
    let q = abs(p) - b + vec2<f32>(rr, rr);
    return length(max(q, vec2<f32>(0.0, 0.0))) + min(max(q.x, q.y), 0.0) - rr;
}

// Equilateral triangle, half-side r, apex pointing up on screen (y is down).
fn sd_tri(p0: vec2<f32>, r: f32) -> f32 {
    let k = 1.7320508;
    var p = vec2<f32>(abs(p0.x) - r, -p0.y + r / k);
    if (p.x + k * p.y > 0.0) {
        p = vec2<f32>(p.x - k * p.y, -k * p.y - p.x) / 2.0;
    }
    p.x = p.x - clamp(p.x, -2.0 * r, 0.0);
    return -length(p) * sign(p.y);
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    // prm.x: 0 fill, 1 stroke, 2 soft, 3 triangle, 4 glow. Add 10 to skip the lamp.
    let unlit = i.prm.x >= 9.5;
    let kind = select(i.prm.x, i.prm.x - 10.0, unlit);
    let ca = cos(i.prm.w);
    let sa = sin(i.prm.w);
    let p = vec2<f32>(ca * i.local.x + sa * i.local.y, -sa * i.local.x + ca * i.local.y);

    var a = 0.0;
    if (kind < 0.5) {
        a = clamp(0.5 - sd_box(p, i.half, i.prm.y), 0.0, 1.0);
    } else if (kind < 1.5) {
        let w = i.prm.z;
        let d = abs(sd_box(p, i.half, i.prm.y) + w * 0.5) - w * 0.5;
        a = clamp(0.5 - d, 0.0, 1.0);
    } else if (kind < 2.5) {
        a = 1.0 - smoothstep(-i.prm.z, i.prm.z, sd_box(p, i.half, i.prm.y));
    } else if (kind < 3.5) {
        a = clamp(0.5 - sd_tri(p, i.prm.z), 0.0, 1.0);
    } else {
        let t = clamp(length(p) / i.half.x, 0.0, 1.0);
        a = (1.0 - t) * (1.0 - t);
    }
    if (a < 0.004) {
        discard;
    }

    var col = i.color.rgb;
    if (!unlit) {
        let d = distance(i.world, g.light.xy);
        let f = 1.0 - smoothstep(g.light.z * 0.15, g.light.z, d);
        col = col * mix(0.84, 1.06, f) + vec3<f32>(0.30, 0.17, 0.04) * 0.07 * f;
    }
    return vec4<f32>(col, i.color.a * a);
}
