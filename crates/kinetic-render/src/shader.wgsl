// Painted triangles. Positions are scene units (origin at the centre, +y up);
// `camera.scale` maps them to clip space. Colours are linear, premultiplied RGBA.
//
// Each vertex names its item's paint. The paint says how to colour the item's fragments
// (a solid colour, or an image) and how to map scene positions into the node's own space,
// where an image or gradient is laid out.

struct Camera {
    scale: vec2<f32>,
    _pad: vec2<f32>,
};

struct Paint {
    // Columns of the inverse of the node's 2x2 transform.
    inverse: vec4<f32>,
    origin: vec2<f32>,
    kind: u32,
    count: u32,
    a: vec2<f32>,
    b: vec2<f32>,
    stops: array<vec4<f32>, 8>,
    offsets: array<vec4<f32>, 2>,
};

const SOLID: u32 = 0u;
const LINEAR: u32 = 1u;
const RADIAL: u32 = 2u;
const IMAGE: u32 = 3u;

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<storage, read> paints: array<Paint>;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct VertexIn {
    @location(0) position: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) paint: u32,
};

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    // The position in the node's own space, before its transform.
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) paint: u32,
};

@vertex
fn vs_main(in: VertexIn) -> VertexOut {
    let p = paints[in.paint];
    var out: VertexOut;
    out.clip = vec4<f32>(in.position * camera.scale, 0.0, 1.0);
    out.color = in.color;
    out.local = mat2x2<f32>(p.inverse.xy, p.inverse.zw) * (in.position - p.origin);
    out.paint = in.paint;
    return out;
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let p = paints[in.paint];
    // Sampled for every fragment, so the sample stays in uniform control flow; items that
    // are not images bind a white texture and ignore it.
    let size = select(vec2<f32>(1.0), p.a, p.kind == IMAGE);
    let uv = vec2<f32>(in.local.x / size.x + 0.5, 0.5 - in.local.y / size.y);
    let texel = textureSample(image, image_sampler, uv);
    if (p.kind == IMAGE) {
        // The texture holds straight alpha in linear light; premultiply, then apply the
        // item's colour, which carries its opacity.
        return vec4<f32>(texel.rgb * texel.a, texel.a) * in.color;
    }
    if (p.kind == LINEAR || p.kind == RADIAL) {
        var t: f32;
        if (p.kind == LINEAR) {
            let d = p.b - p.a;
            t = dot(in.local - p.a, d) / max(dot(d, d), 1e-12);
        } else {
            t = length(in.local - p.a) / max(p.b.x, 1e-12);
        }
        return gradient(p, t) * in.color;
    }
    return in.color;
}

fn offset(p: Paint, i: u32) -> f32 {
    return p.offsets[i / 4u][i % 4u];
}

// The colour at t along the stops, blended in linear premultiplied colour; beyond the ends
// it holds the first and last stops.
fn gradient(p: Paint, t: f32) -> vec4<f32> {
    if (p.count == 0u) {
        return vec4<f32>(0.0);
    }
    if (t <= offset(p, 0u)) {
        return p.stops[0];
    }
    for (var i = 1u; i < p.count; i += 1u) {
        let b = offset(p, i);
        if (t <= b) {
            let a = offset(p, i - 1u);
            let f = select(1.0, (t - a) / (b - a), b > a);
            return mix(p.stops[i - 1u], p.stops[i], f);
        }
    }
    return p.stops[p.count - 1u];
}
