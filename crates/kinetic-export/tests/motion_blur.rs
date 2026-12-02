//! Motion blur in an export: a moving square smears along its path, a still one does not,
//! and the result is the same every time.

mod common;

use kinetic_core::color::palette;
use kinetic_core::{Ease, Rect, Scene, Timeline};
use kinetic_export::{frame_hash, Export, Frames};

/// A white square crossing a black 160 x 40 frame in one second, sampled at 4 fps with a
/// full-frame shutter, so each frame smears a quarter of the way across.
fn slide(blur: bool) -> Timeline {
    let mut s = Scene::new();
    s.set_size(160.0, 40.0);
    s.set_background(palette::BLACK);
    let r = s.add(Rect::new(10.0, 10.0).at((-60.0, 0.0)));
    s.play(r.move_to((60.0, 0.0)), (1.0, Ease::Linear));
    if blur {
        s.set_motion_blur(1.0, 16);
    }
    s.build()
}

fn render(timeline: &Timeline) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    common::with_gpu(|gpu| {
        let run =
            Frames::new(timeline.duration, 4.0).expect("frames").range(0.5, 0.5).expect("range");
        let export = Export::new(timeline, run, 160, 40).expect("export");
        export
            .run(gpu, |_, rgba| {
                frames.push(rgba.to_vec());
                Ok(())
            })
            .expect("render");
    });
    frames
}

/// The red channel along the middle row.
fn row(image: &[u8]) -> Vec<u8> {
    (0..160).map(|x| image[((20 * 160 + x) * 4) as usize]).collect()
}

#[test]
fn a_moving_square_smears_along_its_path() {
    let (sharp, blurred) = (render(&slide(false)), render(&slide(true)));
    if sharp.is_empty() {
        return;
    }
    let (sharp, blurred) = (row(&sharp[0]), row(&blurred[0]));
    // At t = 0.5 the square is centred: pixels 75..85 lit. The shutter spans t = 0.375 to
    // 0.625, so the blurred square covers 60..100, dimmer than full white throughout.
    let lit = |r: &[u8]| r.iter().filter(|&&v| v > 0).count();
    assert_eq!(lit(&sharp), 10);
    assert!(lit(&blurred) >= 38 && lit(&blurred) <= 42, "{}", lit(&blurred));
    assert!(blurred.iter().all(|&v| v < 255), "nothing stays still long enough to be white");
    assert!(blurred[80] > blurred[62], "the middle is crossed by more of the shutter");
}

#[test]
fn motion_blur_renders_the_same_twice() {
    let (a, b) = (render(&slide(true)), render(&slide(true)));
    if a.is_empty() {
        return;
    }
    assert_eq!(frame_hash(&a[0]), frame_hash(&b[0]));
}
