// One instanced rectangle per primitive. The CPU painter addresses a sample
// by its index, so sample (i, j) is the fragment centered at (i + 0.5, j + 0.5).

struct Instance {
    // Left, top, right and bottom edges in clip space.
    @location(0) rect: vec4<f32>,
    // Center in samples, then two values that depend on the primitive.
    @location(1) origin: vec4<f32>,
    // Texels per sample: (du/dx, dv/dx, du/dy, dv/dy).
    @location(2) texel: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) extra: vec4<f32>,
}

struct Varying {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) origin: vec4<f32>,
    @location(1) @interpolate(flat) texel: vec4<f32>,
    @location(2) @interpolate(flat) color: vec4<f32>,
    @location(3) @interpolate(flat) extra: vec4<f32>,
}

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var filtering: sampler;

@vertex
fn vs(@builtin(vertex_index) corner: u32, in: Instance) -> Varying {
    var out: Varying;
    let x = select(in.rect.x, in.rect.z, (corner & 1u) == 1u);
    let y = select(in.rect.y, in.rect.w, (corner & 2u) == 2u);
    out.position = vec4(x, y, 0., 1.);
    out.origin = in.origin;
    out.texel = in.texel;
    out.color = in.color;
    out.extra = in.extra;
    return out;
}

fn offset(in: Varying) -> vec2<f32> {
    return in.position.xy - 0.5 - in.origin.xy;
}

// extra: half the texture side, the side, the mip level.
// Emissive disk. Round the filtered texel to a byte, as the CPU does, then
// add the tinted light. The target clamps the sum.
@fragment
fn light(in: Varying) -> @location(0) vec4<f32> {
    let d = offset(in);
    let uv = in.texel.xy * d.x + in.texel.zw * d.y;
    let half = in.extra.x;
    if dot(uv, uv) >= half * half {
        discard;
    }
    let texel = textureSampleLevel(image, filtering, (uv + half + 0.5) / in.extra.y, in.extra.z);
    let source = floor(texel.rgb * 255. + 0.5);
    let sum = min(floor(source * in.color.rgb + 0.5), vec3(255.));
    return vec4(sum / 255., 0.);
}

// extra.x: 1 / radius². Each channel truncates to a byte before addition.
@fragment
fn glow(in: Varying) -> @location(0) vec4<f32> {
    let d = offset(in);
    let weight = exp(-dot(d, d) * in.extra.x);
    return vec4(min(floor(weight * in.color.rgb), vec3(255.)) / 255., 0.);
}

// A gas sheet absorbs what is behind it and adds its own light.
// color: tint times light, then the fade applied to the absorption.
@fragment
fn veil(in: Varying) -> @location(0) vec4<f32> {
    let d = offset(in);
    let uv = in.texel.xy * d.x + in.texel.zw * d.y;
    let half = in.extra.x;
    if dot(uv, uv) >= half * half {
        discard;
    }
    let texel = textureSampleLevel(image, filtering, (uv + half + 0.5) / in.extra.y, 0.);
    let rgba = floor(texel * 255. + 0.5) / 255.;
    return vec4(in.color.rgb * rgba.rgb, in.color.a * rgba.a);
}

// origin.zw: reach in samples and fade. A bright star with four spikes.
@fragment
fn star(in: Varying) -> @location(0) vec4<f32> {
    let d = offset(in);
    let reach = in.origin.z;
    let r = length(d);
    let core = 0.55 + reach * 0.034;
    let thin = 0.5 + reach * 0.006;
    let left = max(1. - r / reach, 0.);
    let s = sin(0.21);
    let c = cos(0.21);
    let a = (d.x * c + d.y * s) / thin;
    let b = (d.y * c - d.x * s) / thin;
    let q = r / core;
    let intensity = 2.6 * exp(-q * q)
        + 0.34 * exp(-r / (core * 2.1)) * left
        + (exp(-a * a) + exp(-b * b)) * 0.9 * left * left * left;
    let alpha = in.origin.w * (1. - exp(-1.5 * intensity));
    let white = min(intensity * 0.55, 1.);
    let tint = in.color.rgb;
    return vec4(tint + (1. - tint) * white, alpha);
}
