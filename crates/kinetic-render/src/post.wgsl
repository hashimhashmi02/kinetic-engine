// Fullscreen passes over layer textures: compositing a layer onto a canvas, and one
// direction of a separable Gaussian blur. Textures hold linear, premultiplied RGBA; every
// pass reads whole pixels with textureLoad, so nothing is filtered or shifted.

struct Params {
    // Blur: one pixel step along the blur, (1, 0) or (0, 1).
    direction: vec2<i32>,
    // Blur: taps either side of the centre, and the spacing between taps.
    radius: i32,
    step: i32,
    // Blur: the Gaussian's standard deviation in pixels.
    sigma: f32,
    // Composite: what the layer is multiplied by.
    factor: f32,
    _pad: vec2<f32>,
};

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> params: Params;

// One triangle covering the whole target.
@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_composite(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(source, vec2<i32>(at.xy), 0) * params.factor;
}

@fragment
fn fs_blur(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(source));
    let centre = vec2<i32>(at.xy);
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var k = -params.radius; k <= params.radius; k += params.step) {
        let x = f32(k);
        let weight = exp(-0.5 * x * x / (params.sigma * params.sigma));
        // Past the edge the layer is empty: it holds nothing outside the frame.
        let q = centre + params.direction * k;
        if (all(q >= vec2<i32>(0)) && all(q < size)) {
            sum += textureLoad(source, q, 0) * weight;
        }
        total += weight;
    }
    return sum / total;
}
