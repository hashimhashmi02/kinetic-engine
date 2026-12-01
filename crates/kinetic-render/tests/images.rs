//! Image nodes: placed, scaled, turned and faded like shapes, decoded once and shared.

mod common;

use std::sync::Arc;

use kinetic_core::color::palette;
use kinetic_core::{Group, Image, ImageData, Rect, Scene};
use kinetic_render::{render_to_rgba, Frame, Offscreen, Renderer, TARGET_FORMAT};

/// A PNG `w` x `h` pixels: red on the left half, blue on the right, the bottom row green.
fn quadrants(w: u32, h: u32) -> Vec<u8> {
    let mut pixels = Vec::new();
    for y in 0..h {
        for x in 0..w {
            pixels.extend(if y == h - 1 {
                [0, 255, 0, 255]
            } else if x < w / 2 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            });
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().expect("header").write_image_data(&pixels).expect("data");
    out
}

fn pixel(image: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let at = ((y * width + x) * 4) as usize;
    [image[at], image[at + 1], image[at + 2], image[at + 3]]
}

fn near(a: [u8; 4], b: [u8; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 3)
}

fn render(s: Scene, w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::new();
    common::with_gpu(|gpu| {
        let frame = Frame::from_state(&s.build().evaluate(0.0), 0.1);
        let mut renderer = Renderer::new(&gpu.device, TARGET_FORMAT);
        out = render_to_rgba(gpu, &mut renderer, w, h, &frame).expect("render");
    });
    out
}

#[test]
fn an_image_fills_its_rectangle_the_right_way_up() {
    let mut s = Scene::new();
    s.set_size(200.0, 100.0);
    s.set_background(palette::BLACK);
    // 8 x 4 pixels stretched over the whole frame: 25 frame pixels per image pixel.
    s.add(Image::from_bytes(quadrants(8, 4)).expect("png").size(200.0, 100.0));
    let image = render(s, 200, 100);
    if image.is_empty() {
        return;
    }
    assert!(near(pixel(&image, 200, 40, 30), [255, 0, 0, 255]), "{:?}", pixel(&image, 200, 40, 30));
    assert!(near(pixel(&image, 200, 160, 30), [0, 0, 255, 255]));
    // The image's last row is at the bottom of the frame.
    assert!(near(pixel(&image, 200, 40, 95), [0, 255, 0, 255]), "{:?}", pixel(&image, 200, 40, 95));
}

#[test]
fn an_image_turns_scales_and_fades_with_its_group() {
    let mut s = Scene::new();
    s.set_size(200.0, 200.0);
    s.set_background(palette::BLACK);
    let g = s.add(Group::new().rotation(std::f64::consts::FRAC_PI_2).opacity(0.5));
    s.add_to(&g, Image::from_bytes(quadrants(8, 4)).expect("png").size(160.0, 80.0));
    let image = render(s, 200, 200);
    if image.is_empty() {
        return;
    }
    // Turned a quarter left: the image's left (red) half is now at the bottom, its right
    // (blue) half at the top, and its bottom (green) row on the right. Half faded.
    // 50% linear red over black is sRGB 188.
    let bottom = pixel(&image, 200, 85, 150);
    assert!(bottom[0].abs_diff(188) <= 3 && bottom[1] < 10 && bottom[2] < 10, "{bottom:?}");
    let top = pixel(&image, 200, 85, 50);
    assert!(top[2] > 150 && top[0] < 10, "{top:?}");
    let right = pixel(&image, 200, 137, 100);
    assert!(right[1] > 150 && right[0] < 10, "{right:?}");
    // Nothing outside the image.
    assert_eq!(pixel(&image, 200, 20, 20), [0, 0, 0, 255]);
}

#[test]
fn jpeg_images_decode_too() {
    let mut rgb = image::RgbImage::new(16, 16);
    for p in rgb.pixels_mut() {
        *p = image::Rgb([30, 160, 220]);
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode_image(&rgb)
        .expect("encode");
    let mut s = Scene::new();
    s.set_size(32.0, 32.0);
    s.add(Image::from_bytes(jpeg).expect("jpeg").size(32.0, 32.0));
    let image = render(s, 32, 32);
    if image.is_empty() {
        return;
    }
    let centre = pixel(&image, 32, 16, 16);
    assert!(
        near(centre, [30, 160, 220, 255])
            || centre.iter().zip([30, 160, 220]).all(|(a, b)| a.abs_diff(b) <= 4),
        "{centre:?}"
    );
}

#[test]
fn one_image_is_decoded_once_however_often_it_is_shown() {
    common::with_gpu(|gpu| {
        let data = Arc::new(ImageData::from_bytes(quadrants(8, 4)).expect("png"));
        let mut s = Scene::new();
        let a = s.add(Image::new(data.clone()).width(80.0).at((-50.0, 0.0)));
        s.add(Image::new(data).width(40.0).at((50.0, 0.0)));
        s.play(a.move_to((0.0, 50.0)), 1.0);
        let tl = s.build();
        let mut renderer = Renderer::new(&gpu.device, TARGET_FORMAT);
        let target = Offscreen::new(gpu, 64, 36).expect("target");
        let mut pixels = Vec::new();
        for t in [0.0, 0.5, 1.0] {
            let frame = Frame::from_state(&tl.evaluate(t), 0.5);
            target.render(gpu, &mut renderer, &frame, &mut pixels).expect("render");
        }
        assert_eq!(renderer.images_decoded(), 1);
        assert_eq!(renderer.images_held(), 1);
    });
}

#[test]
fn an_image_that_cannot_be_decoded_shows_a_checkerboard() {
    // A valid header, so the scene accepts it, followed by nothing decodable.
    let mut bytes = quadrants(4, 4);
    bytes.truncate(40);
    let mut s = Scene::new();
    s.set_size(20.0, 20.0);
    s.set_background(palette::BLACK);
    s.add(Image::from_bytes(bytes).expect("header reads").size(20.0, 20.0));
    s.add(Rect::new(1.0, 1.0).opacity(0.0));
    let image = render(s, 20, 20);
    if image.is_empty() {
        return;
    }
    let corner = pixel(&image, 20, 2, 2);
    assert!(corner[0] > 200 && corner[2] > 200 && corner[1] < 30, "magenta: {corner:?}");
}
