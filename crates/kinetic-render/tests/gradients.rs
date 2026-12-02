//! Gradient fills on the GPU: blended in linear light, laid out in the node's own space.

mod common;

use kinetic_core::color::palette;
use kinetic_core::{Circle, Gradient, LinearRgba, Rect, Scene};
use kinetic_render::{render_to_rgba, Frame, Renderer, TARGET_FORMAT};

const RED: LinearRgba = LinearRgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
const BLUE: LinearRgba = LinearRgba { r: 0.0, g: 0.0, b: 1.0, a: 1.0 };

fn render(s: Scene, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    common::with_gpu(|gpu| {
        let frame = Frame::from_state(&s.build().evaluate(0.0), 0.1);
        let mut renderer = Renderer::new(&gpu.device, TARGET_FORMAT);
        out = render_to_rgba(gpu, &mut renderer, w, h, &frame).expect("render");
    });
    out
}

fn pixel(image: &[u8], w: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * w + x) * 4) as usize;
    [image[at], image[at + 1], image[at + 2], image[at + 3]]
}

fn near(a: [u8; 4], b: [u8; 4], slack: u8) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= slack)
}

#[test]
fn a_linear_gradient_blends_in_linear_light() {
    let mut s = Scene::new();
    s.set_size(200.0, 20.0);
    s.set_background(palette::BLACK);
    let g = Gradient::linear((-100.0, 0.0), (100.0, 0.0), [(0.0, RED), (1.0, BLUE)]);
    s.add(Rect::new(200.0, 20.0).fill_gradient(g));
    let image = render(s, 200, 20);
    if image.is_empty() {
        return;
    }
    assert!(
        near(pixel(&image, 200, 0, 10), [255, 0, 0, 255], 12),
        "{:?}",
        pixel(&image, 200, 0, 10)
    );
    assert!(near(pixel(&image, 200, 199, 10), [0, 0, 255, 255], 12));
    // Half red and half blue in linear light is sRGB 188 for each, not 128.
    assert!(
        near(pixel(&image, 200, 100, 10), [188, 0, 188, 255], 3),
        "{:?}",
        pixel(&image, 200, 100, 10)
    );
}

#[test]
fn a_radial_gradient_fades_out_from_its_centre() {
    let mut s = Scene::new();
    s.set_size(100.0, 100.0);
    s.set_background(palette::BLACK);
    let g =
        Gradient::radial((0.0, 0.0), 40.0, [(0.0, palette::WHITE), (1.0, LinearRgba::TRANSPARENT)]);
    s.add(Circle::new(45.0).fill_gradient(g));
    let image = render(s, 100, 100);
    if image.is_empty() {
        return;
    }
    assert!(pixel(&image, 100, 50, 50)[0] >= 250, "white at the centre");
    let half = pixel(&image, 100, 70, 50)[0]; // 20 units out: half white over black
    assert!(half.abs_diff(188) <= 4, "{half}");
    assert_eq!(pixel(&image, 100, 93, 50)[0], 0, "past the last stop: transparent");
}

#[test]
fn the_gradient_turns_and_fades_with_its_node() {
    let mut s = Scene::new();
    s.set_size(100.0, 100.0);
    s.set_background(palette::BLACK);
    let g = Gradient::linear((-40.0, 0.0), (40.0, 0.0), [(0.0, RED), (1.0, BLUE)]);
    s.add(
        Rect::new(80.0, 80.0).fill_gradient(g).rotation(std::f64::consts::FRAC_PI_2).opacity(0.5),
    );
    let image = render(s, 100, 100);
    if image.is_empty() {
        return;
    }
    // Turned a quarter left, the gradient's start (red) is at the bottom; half faded.
    let bottom = pixel(&image, 100, 50, 88);
    let top = pixel(&image, 100, 50, 12);
    assert!(bottom[0] > 150 && bottom[2] < 40, "{bottom:?}");
    assert!(top[2] > 150 && top[0] < 40, "{top:?}");
    assert!(bottom[0] < 200, "half faded: {bottom:?}");
}
