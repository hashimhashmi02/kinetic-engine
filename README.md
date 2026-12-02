# Kinetic

A native, GPU-accelerated motion engine. Write animations in Rust, watch them live, scrub the timeline, export to MP4.

> Status: early development. See [docs/MILESTONES.md](docs/MILESTONES.md) for what works today.

```rust
fn scene(s: &mut Scene) {
    let circle = s.add(Circle::new(80.0).fill(palette::blue()));
    let bars: Vec<_> = (0..5).map(|i| s.add(Rect::new(40.0, 120.0).at((i as f64 * 120.0, -200.0)))).collect();

    s.play(circle.scale_to(1.5), (0.6, Ease::OutBack));
    s.parallel([circle.move_to((0.0, 60.0)), circle.fill_to(red)], (1.0, CubicBezier::EASE));
    s.play(circle.move_to((300.0, 0.0)), spring().stiffness(180.0).damping(10.0));
    s.stagger(bars.iter().map(|b| b.fade_to(1.0)), (0.5, Ease::OutCubic), 0.08);
}
```

**[See the landing page](https://hashimhashmi02.github.io/kinetic-engine/)**: follow Kin through Old Delhi and scrub the street with your scroll.

## Why

- **Scrubbable by construction.** Scene code compiles to a timeline up front, so any frame is a pure function of time.
- **Springs without simulation.** Closed-form solutions, so springs scrub and export exactly like easings.
- **Everything is a path.** Shapes and text share one vector pipeline, so anything can morph into anything.
- **A real scene graph.** Groups, images, gradients, an animatable camera, blur, glow and motion blur, all scrubbable like everything else.
- **Hot reload.** Save the scene file and the preview updates in place.

## Layout

| Crate | Role |
|---|---|
| `kinetic-core` | Scene graph, properties, timeline, easing, springs, morphs, text shaping |
| `kinetic-vector` | Paths, tessellation, morphing |
| `kinetic-text` | Reserved; text shaping lives in `kinetic-core` |
| `kinetic-render` | wgpu renderer and post-processing |
| `kinetic-export` | Frames to video through ffmpeg, or to PNG files |
| `kinetic-reload` | Builds, loads and hot reloads scene crates |
| `kinetic-editor` | Viewport, timeline, inspector, export dialog |
| `kinetic-cli` | `kinetic new`, `preview`, `render`, `doctor` |

## Building

Requires stable Rust and, for video export, `ffmpeg` on `PATH`. `kinetic doctor` checks the toolchain, the GPU and ffmpeg.

```bash
cargo test --workspace
cargo run -p kinetic-cli -- preview scenes/hello
```

The editor rebuilds and reloads the scene every time you save one of its files, and keeps the playhead where it was. A broken build shows the compiler's errors while the last good version keeps playing. `kinetic preview` with no folder reopens the last scene, in the window layout you left.

In the editor, click a shape to inspect its properties at the playhead, scrub on the timeline, zoom the viewport with the wheel, and export with Ctrl+E.

| Keys | Does |
|---|---|
| Space | Play or pause |
| Left, Right (Shift for ten) | Step a frame |
| Home, End | Jump to the start or end |
| L | Loop or stop at the end |
| [ and ] | Slower, faster |
| F | Fit the scene in the viewport |
| G | Safe-area guides |
| Escape | Clear the selection |
| Ctrl+E | Export |

Start a scene of your own:

```bash
cargo run -p kinetic-cli -- new scenes/my-scene
cargo run -p kinetic-cli -- preview scenes/my-scene
```

The examples live in `scenes/`: `hello` shows easings, a spring and a stagger; `morph` draws outlines on with `trim`, morphs a circle into a square, a kite and a star, and closes a ring into a disc; `text` pops letters in one by one and turns Hello into World and then नमस्ते.

```rust
s.play(hero.trim_to(0.0, 1.0), (1.2, Ease::InOutCubic));           // draw the outline on
s.play(hero.morph_to(Star::new(5, 160.0, 66.0)), Spring::WOBBLY);  // any shape into any shape
```

Groups, images, the camera and effects:

```rust
let logo = s.add(Image::from_bytes(include_bytes!("logo.png")).unwrap().width(320.0));
let card = s.add(Group::new().at((0.0, -120.0)).glow(0.8, 12.0));
s.add_to(&card, Rect::new(300.0, 60.0).fill_gradient(Gradient::linear((-150.0, 0.0), (150.0, 0.0), [(0.0, a), (1.0, b)])));
let camera = s.camera();
s.play(Action::all([camera.zoom_to(1.5), camera.blur_to(0.0)]), (1.2, Ease::InOutCubic));
s.set_motion_blur(0.5, 16);
```

`kinetic bench scenes/text` reports how long each frame takes to draw at 1080p.

Export a scene to video, or to PNG frames without ffmpeg:

```bash
cargo run -p kinetic-cli -- render scenes/hello -o out/hello.mp4
cargo run -p kinetic-cli -- render scenes/text -o out/text.mp4 --size 1920x1080 --fps 30 --range 2..5
cargo run -p kinetic-cli -- render scenes/morph --frames out/morph
```

Every frame is rendered from its own time, so two renders of a scene are identical byte for byte.

Timings are written as seconds (`0.6`), seconds with an easing (`(0.6, Ease::OutBack)`), seconds with a cubic bezier (`(0.6, CubicBezier::EASE)`), or a spring, which lasts until it settles.

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.

The bundled Poppins font is © The Poppins Project Authors and licensed under the [SIL Open Font License 1.1](crates/kinetic-core/fonts/OFL.txt).
