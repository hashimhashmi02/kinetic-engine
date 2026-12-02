//! Layers and effects on the GPU: an untouched layer changes nothing, blur spreads light
//! without losing any, glow adds light around a shape, layers nest, and averaging frames
//! blends them.

mod common;

use kinetic_core::color::{palette, srgb_to_linear};
use kinetic_core::{Ease, Group, Rect, Scene};
use kinetic_render::{render_to_rgba, Frame, Layer, Offscreen, Renderer, TARGET_FORMAT};

const W: u32 = 128;
const H: u32 = 64;

/// A white 32 x 32 square in the middle of a black 128 x 64 frame.
fn square(s: &mut Scene, effect: impl FnOnce(Rect) -> Rect) {
    s.set_size(f64::from(W), f64::from(H));
    s.set_background(palette::BLACK);
    s.add(effect(Rect::new(32.0, 32.0).fill(palette::WHITE)));
}

fn draw(frame: &Frame) -> Vec<u8> {
    let mut out = Vec::new();
    common::with_gpu(|gpu| {
        let mut renderer = Renderer::new(&gpu.device, TARGET_FORMAT);
        out = render_to_rgba(gpu, &mut renderer, W, H, frame).expect("render");
    });
    out
}

fn scene_frame(s: Scene, t: f64) -> Frame {
    Frame::from_state(&s.build().evaluate(t), 0.1)
}

/// Linear red channel of every pixel.
fn light(image: &[u8]) -> Vec<f32> {
    image.as_chunks::<4>().0.iter().map(|p| srgb_to_linear(f32::from(p[0]) / 255.0)).collect()
}

fn at(image: &[u8], x: u32, y: u32) -> u8 {
    image[((y * W + x) * 4) as usize]
}

#[test]
fn a_layer_without_effects_draws_as_if_there_were_none() {
    let mut s = Scene::new();
    square(&mut s, |r| r);
    let plain = scene_frame(s, 0.0);
    let mut layered = plain.clone();
    layered.layers = vec![Layer { start: 0, end: 1, ..Layer::default() }];
    let (a, b) = (draw(&plain), draw(&layered));
    if a.is_empty() {
        return;
    }
    let worst = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    assert!(worst <= 1, "layered differs by {worst}");
}

#[test]
fn blur_spreads_light_without_losing_any() {
    let mut s = Scene::new();
    square(&mut s, |r| r);
    let sharp = draw(&scene_frame(s, 0.0));
    let mut s = Scene::new();
    square(&mut s, |r| r.blur(4.0));
    let blurred = draw(&scene_frame(s, 0.0));
    if sharp.is_empty() {
        return;
    }
    let total = |image: &[u8]| light(image).iter().map(|&v| f64::from(v)).sum::<f64>();
    let (before, after) = (total(&sharp), total(&blurred));
    assert!((after / before - 1.0).abs() < 0.01, "light {before} -> {after}");
    // The middle stays white, the edge is half covered, and light reaches past it.
    assert!(at(&blurred, 64, 32) >= 250);
    let edge = srgb_to_linear(f32::from(at(&blurred, 80, 32)) / 255.0);
    assert!((edge - 0.5).abs() < 0.08, "edge {edge}");
    assert!(at(&blurred, 86, 32) > 10 && at(&sharp, 86, 32) == 0);
}

#[test]
fn glow_adds_light_around_the_shape() {
    let mut s = Scene::new();
    square(&mut s, |r| r.glow(1.0, 6.0));
    let glowing = draw(&scene_frame(s, 0.0));
    if glowing.is_empty() {
        return;
    }
    assert_eq!(at(&glowing, 64, 32), 255, "the shape itself stays");
    assert!(at(&glowing, 86, 32) > 20, "light beyond the edge: {}", at(&glowing, 86, 32));
    assert_eq!(at(&glowing, 2, 2), 0, "far away stays dark");
}

#[test]
fn layers_nest_and_the_camera_blurs_everything() {
    let mut s = Scene::new();
    s.set_size(f64::from(W), f64::from(H));
    s.set_background(palette::BLACK);
    let g = s.add(Group::new().blur(2.0));
    s.add_to(&g, Rect::new(20.0, 20.0).at((-30.0, 0.0)).glow(1.0, 4.0));
    s.add(Rect::new(20.0, 20.0).at((30.0, 0.0)));
    let camera = s.camera();
    s.play(camera.blur_to(3.0), (1.0, Ease::Linear));
    let tl = s.build();
    let sharp = draw(&Frame::from_state(&tl.evaluate(0.0), 0.1));
    let soft = draw(&Frame::from_state(&tl.evaluate(1.0), 0.1));
    if sharp.is_empty() {
        return;
    }
    // At 0 only the group is soft; the right square's edge is crisp. At 1 the camera
    // softens it too.
    let right_edge = |image: &[u8]| at(image, 104, 32);
    assert!(right_edge(&sharp) < 5, "{}", right_edge(&sharp));
    assert!(right_edge(&soft) > 20, "{}", right_edge(&soft));
    assert!(at(&sharp, 18, 32) > 20, "the group's blur and glow reach out");
}

#[test]
fn averaging_frames_blends_them() {
    common::with_gpu(|gpu| {
        let mut s = Scene::new();
        s.set_size(f64::from(W), f64::from(H));
        s.set_background(palette::BLACK);
        let r = s.add(Rect::new(20.0, 20.0).at((-30.0, 0.0)));
        s.play(r.move_to((30.0, 0.0)), (1.0, Ease::Linear));
        let tl = s.build();
        let frames = [0.0, 1.0].map(|t| Frame::from_state(&tl.evaluate(t), 0.1));
        let mut renderer = Renderer::new(&gpu.device, TARGET_FORMAT);
        let target = Offscreen::new(gpu, W, H).expect("target");
        let mut pixels = Vec::new();
        target.render_average(gpu, &mut renderer, &frames, &mut pixels).expect("render");
        // Each square is there half the time: half the light, sRGB 188.
        let left = pixels[((32 * W + 34) * 4) as usize];
        let right = pixels[((32 * W + 94) * 4) as usize];
        assert!(left.abs_diff(188) <= 2 && right.abs_diff(188) <= 2, "{left} {right}");
        assert_eq!(pixels[((32 * W + 64) * 4) as usize], 0);
    });
}
