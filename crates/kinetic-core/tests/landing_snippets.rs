//! The code shown on the landing page (`site/src/pages/index.astro`) compiles and does
//! what the page says. When either changes, change both: the page must not show an API
//! the engine does not have.

use kinetic_core::color::palette;
use kinetic_core::{spring, Circle, DVec2, Ease, Polygon, Rect, Scene, Text};

/// "What a scene looks like", in the page's plain section, line for line.
fn scene(s: &mut Scene) {
    let kite = s.add(Polygon::new(4, 80.0).fill(palette::red()));
    let title = s.add_text(Text::new("नमस्ते").size(64.0).at((0.0, -160.0)));

    s.play(kite.scale_to(1.5), (0.6, Ease::OutBack));
    s.parallel([kite.morph_to(Circle::new(60.0)), title.text_to("Hello")], 1.0);
    s.play(kite.move_to((300.0, 0.0)), spring().stiffness(180.0));
}

#[test]
fn the_plain_section_scene_builds_and_ends_where_it_says() {
    let mut s = Scene::new();
    scene(&mut s);
    let timeline = s.build();
    let end = timeline.evaluate(timeline.duration);
    assert_eq!(end.nodes[0].props.position, DVec2::new(300.0, 0.0));
    assert_eq!(end.nodes[0].props.scale, DVec2::splat(1.5));
}

#[test]
fn the_chapter_snippets_use_real_calls() {
    let mut s = Scene::new();
    let rickshaw = s.add(Rect::new(80.0, 40.0));
    let lane_end = (400.0, 0.0);
    // Chapter 2, tween.
    s.play(rickshaw.move_to(lane_end), (2.0, Ease::InOutCubic));
    // Chapter 3, spring.
    let _ = spring().stiffness(180.0).damping(8.0);
    // Chapter 4, morph.
    let brass = s.add(Circle::new(40.0));
    let next_shape = Polygon::new(6, 40.0);
    s.play(brass.morph_to(next_shape), 0.8);
    // Chapter 5, text.
    let board = s.add_text(Text::new("नमस्ते"));
    s.play(board.text_to("Hello"), 1.0);
    // Chapter 6, timeline.
    let timeline = s.build();
    let t = 1.5;
    let frame = timeline.evaluate(t);
    assert_eq!(frame.time, t);
}
