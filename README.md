# Kinetic

A native, GPU-accelerated motion engine. Write animations in Rust, watch them reload as you save, scrub the timeline, render to MP4. Every frame is a pure function of time.

[![Kin throws a red kite into the dusk sky over the old city's rooftops](docs/media/kin-film.gif)](https://hashimhashmi02.github.io/kinetic-engine/#film)

*Kin's First Kite, a forty-one second short made in Kinetic. [Watch it on the landing page](https://hashimhashmi02.github.io/kinetic-engine/#film), or render it yourself with `cargo run -p kinetic-cli -- render scenes/kin-film`.*

## Quickstart

You need stable Rust, a GPU with Vulkan, Metal or DirectX 12, and `ffmpeg` on `PATH` for video and sound. On Linux, building also needs the ALSA headers (`libasound2-dev` on Debian and Ubuntu, `alsa-lib-devel` on Fedora).

```bash
git clone https://github.com/hashimhashmi02/kinetic-engine
cd kinetic-engine
cargo run -p kinetic-cli -- doctor                # checks Rust, the GPU and ffmpeg
cargo run -p kinetic-cli -- preview scenes/hello  # opens the editor
```

![A blue circle grows, crosses the frame turning red and springs to a stop while five bars arrive and tip over](docs/media/hello.gif)

Start a scene of your own, open it, and edit `scenes/my-scene/src/lib.rs`. Every save rebuilds the scene and reloads it in place, keeping the playhead where it was; a broken build shows the compiler's errors while the last good version keeps playing.

```bash
cargo run -p kinetic-cli -- new scenes/my-scene
cargo run -p kinetic-cli -- preview scenes/my-scene
cargo run -p kinetic-cli -- render scenes/my-scene -o out/my-scene.mp4
```

A scene is a crate with one function. It runs once, and what it plays becomes a timeline:

```rust
use kinetic_core::color::palette;
use kinetic_core::{spring, Circle, Ease, Scene};

pub fn scene(s: &mut Scene) {
    let dot = s.add(Circle::new(60.0).fill(palette::blue()).opacity(0.0));

    s.play(dot.fade_to(1.0), 0.4);
    s.play(dot.move_to((300.0, 0.0)), (0.8, Ease::OutBack));
    s.play(dot.move_to((-300.0, 0.0)), spring().stiffness(180.0).damping(12.0));
    s.wait(0.5);
}

kinetic_core::kinetic_scene!(scene);
```

### Without a clone

Each [release](https://github.com/hashimhashmi02/kinetic-engine/releases/latest) has a `kinetic` binary for Windows, Linux and macOS (Apple silicon and Intel). Unpack it somewhere on your `PATH`. You still need stable Rust, because a scene is a Rust crate that `kinetic` builds as you edit it.

```bash
kinetic doctor
kinetic new my-scene      # a scene crate that gets kinetic-core from GitHub
kinetic preview my-scene
kinetic render my-scene   # writes out/my-scene.mp4
```

The binaries are not signed, so Windows may warn before the first run. If macOS refuses to open one, run `xattr -d com.apple.quarantine kinetic` once.

## Why

- **Scrubbable by construction.** Scene code compiles to a timeline up front, so any frame is a pure function of time. Scrubbing, hot reload, export and the golden tests all ask the same question: what is on screen at `t`?
- **Springs without simulation.** Springs are solved in closed form, so they scrub, rewind and export exactly like easings.
- **Everything is a path.** Shapes and text share one vector pipeline, so anything can morph into anything.
- **Deterministic.** No wall clock, no unseeded randomness, no hash-map order in evaluation. Two renders of a scene are identical byte for byte.

## API tour

Everything here is in `kinetic-core`, the only crate a scene depends on. The snippets are compiled by `cargo test --doc`.

### Nodes and handles

`s.add` puts a node in the scene and returns a typed handle. Builder methods set where a node starts; handle methods describe changes, which do nothing until they are played. Scene units are pixels of a 1280 × 720 frame, with the origin in the middle and y up. Colours are given in sRGB hex and blended in linear light.

```rust
use kinetic_core::{Circle, LinearRgba, Polygon, Rect, RoundedRect, Scene, Star};

fn nodes(s: &mut Scene) {
    let red = LinearRgba::from_hex(0xd8402f);
    let sun = s.add(Circle::new(80.0).fill(red).at((-300.0, 100.0)));
    let card = s.add(RoundedRect::new(240.0, 140.0, 16.0).fill(LinearRgba::from_hex(0x39436b)));
    s.add(Rect::new(1280.0, 120.0).fill(LinearRgba::from_hex(0x1a141f)).at((0.0, -300.0)));
    s.add(Polygon::new(6, 50.0).stroke(red, 4.0).fill(LinearRgba::TRANSPARENT).at((300.0, 0.0)));
    s.add(Star::new(5, 60.0, 26.0).fill(red).rotation(0.2).opacity(0.8));

    s.play(sun.move_to((300.0, 100.0)), 1.0);
    s.play(card.scale_to(1.2), 0.3);
}
```

### Timing

A timing is seconds, seconds with an easing, seconds with a cubic bezier, or a spring that lasts until it settles.

```rust
use kinetic_core::{spring, Circle, CubicBezier, Ease, Scene, Spring};

fn timing(s: &mut Scene) {
    let dot = s.add(Circle::new(40.0));
    s.play(dot.move_to((100.0, 0.0)), 0.5); // linear
    s.play(dot.move_to((200.0, 0.0)), (0.5, Ease::InOutCubic));
    s.play(dot.move_to((300.0, 0.0)), (0.5, CubicBezier::new(0.2, 0.9, 0.1, 1.0)));
    s.play(dot.move_to((0.0, 0.0)), spring().stiffness(180.0).damping(10.0));
    s.play(dot.scale_to(2.0), Spring::WOBBLY);
}
```

### Lines of action

A cursor tracks where the next change starts. `play` and `sequence` run changes one after another, `parallel` runs them together, `stagger` starts them a beat apart, and `wait` holds. `branch` runs a second line of action from the current time and puts the cursor back, for a blink in the middle of a walk or a camera move under a performance. `set` changes where a node starts.

```rust
use kinetic_core::{Action, Circle, Ease, Rect, Scene};

fn lines(s: &mut Scene) {
    let ball = s.add(Circle::new(30.0));
    let bars: Vec<_> = (0..5).map(|i| s.add(Rect::new(40.0, 120.0).at((i as f64 * 60.0, -200.0)))).collect();

    s.set(ball.fade_to(0.0));
    s.play(ball.fade_to(1.0), 0.3);
    s.parallel([ball.move_to((200.0, 0.0)), ball.scale_to(1.5)], (0.8, Ease::OutCubic));
    s.branch(|s| {
        s.wait(0.2);
        s.play(ball.rotate_to(1.0), 0.4);
    });
    s.stagger(bars.iter().map(|b| b.fade_to(0.5)), (0.4, Ease::OutCubic), 0.08);
    s.wait(0.5);
    s.play(Action::all([ball.move_to((0.0, 0.0)), ball.scale_to(1.0)]), 0.6);
}
```

### Paths and morphing

Any shape morphs into any other: outlines are resampled, matched and wound the same way once, when the scene is built. `trim` draws an outline on. Paths come from a builder or from SVG path data.

![An outline draws itself on, then a circle becomes a square, a kite and a star](docs/media/morph.gif)

```rust
use kinetic_core::{Circle, Ease, LinearRgba, PathData, PathShape, Scene, Spring, Star};

fn shapes(s: &mut Scene) -> Result<(), kinetic_core::SvgPathError> {
    let bone = LinearRgba::from_hex(0xe2d6bf);
    let ring = s.add(Circle::new(120.0).fill(LinearRgba::TRANSPARENT).stroke(bone, 6.0).trim(0.0, 0.0));
    s.play(ring.trim_to(0.0, 1.0), (1.2, Ease::InOutCubic));
    s.play(ring.morph_to(Star::new(5, 160.0, 66.0).fill(bone)), Spring::WOBBLY);

    let kite = PathData::from_svg("M0,-48 L42,-6 L0,48 L-42,-6 Z")?;
    let wave = PathData::new().move_to((-200.0, 0.0)).quad_to((0.0, 120.0), (200.0, 0.0));
    s.add(PathShape::new(kite).fill(LinearRgba::from_hex(0xd8402f)));
    s.add(PathShape::new(wave).fill(LinearRgba::TRANSPARENT).stroke(bone, 3.0));
    Ok(())
}
```

### Text

Text is shaped with a bundled font when the scene is built, so it plays the same everywhere. Each glyph is a node you can animate, and `text_to` morphs one text into another glyph by glyph, across scripts.

![Kinetic's letters pop up one by one, then Hello turns into World and into नमस्ते](docs/media/text.gif)

```rust
use kinetic_core::{Ease, Scene, Spring, Text};

fn words(s: &mut Scene) {
    let title = s.add_text(Text::new("Kinetic").bold().size(150.0).at((0.0, 150.0)));
    let greeting = s.add_text(Text::new("Hello").size(120.0).at((0.0, -170.0)));

    let letters = s.glyphs(title);
    s.parallel(letters.iter().map(|g| g.scale_to(0.0)), 0.0);
    s.stagger(letters.iter().map(|g| g.scale_to(1.0)), Spring::WOBBLY, 0.07);
    s.play(greeting.text_to("World"), (0.9, Ease::InOutCubic));
    s.play(greeting.text_to("नमस्ते"), (0.9, Ease::InOutCubic));
}
```

### Groups, the camera and effects

Groups move, scale, fade and blur everything inside them. The camera pans, zooms and turns the view; nodes added to it stay put on screen, like titles over a moving shot. Blur and glow animate like any other property, and motion blur averages moments across each frame's shutter.

```rust
use kinetic_core::{Ease, Gradient, Group, LinearRgba, Rect, Scene, Text};

fn world(s: &mut Scene) {
    let (dusk, gold) = (LinearRgba::from_hex(0x4d3b58), LinearRgba::from_hex(0xe9a66a));
    let city = s.add(Group::new().at((0.0, -120.0)));
    s.add_to(&city, Rect::new(1600.0, 400.0).fill_gradient(Gradient::linear((0.0, 200.0), (0.0, -200.0), [(0.0, dusk), (1.0, gold)])));
    let lamp = s.add_to(&city, Rect::new(40.0, 60.0).fill(gold).glow(0.0, 18.0));

    let camera = s.camera();
    let title = s.add_text_to(&camera, Text::new("Dusk").size(64.0).at((0.0, 260.0)));

    s.parallel([camera.pan_to((200.0, 0.0)), camera.zoom_to(1.4)], (2.0, Ease::InOutCubic));
    s.play(lamp.glow_to(0.9), 0.6);
    s.parallel([city.blur_to(6.0), title.fade_to(0.0)], 1.0);
    s.set_motion_blur(0.5, 8);
}
```

`Image::from_bytes` adds a PNG or JPEG. Things that follow other moving things, like a kite string tied to a hand, can be sampled from a built copy of the scene and added back as tracks: see `scenes/kin-film/src/kites.rs`.

### Rendering

```bash
cargo run -p kinetic-cli -- render scenes/hello -o out/hello.mp4
cargo run -p kinetic-cli -- render scenes/text -o out/text.mp4 --size 1920x1080 --fps 30 --range 2..5
cargo run -p kinetic-cli -- render scenes/morph --frames out/morph   # PNG frames, no ffmpeg needed
cargo run -p kinetic-cli -- bench scenes/text                       # how long each frame takes
```

Frame `n` is rendered at time `n / fps`, never by adding up frame times, so a render never drifts and any frame can be rendered on its own.

### Sound

A scene can name one finished soundtrack, as a path relative to its crate. It plays from time 0, and `kinetic render` mixes it into the video as AAC, padded with silence or cut to the last frame:

```rust
use kinetic_core::Scene;

fn scene(s: &mut Scene) {
    s.set_soundtrack("audio/soundtrack.m4a");
}
```

A `--range` render hears its own stretch of the sound. `--audio <file>` uses another file, `--no-audio` makes a silent video, and PNG frames never have sound. The preview plays the soundtrack with the playhead (M or the Sound toggle mutes it), and the editor's video exports carry it too. The soundtrack is never read while the timeline is evaluated, so the sound is cut to the picture, not the other way round. *Kin's First Kite* is scored this way from real, licensed recordings: see [its sound brief](scenes/kin-film/audio/SOUND_BRIEF.md) and [credits](scenes/kin-film/audio/CREDITS.md).

## Examples

The scenes in [`scenes/`](scenes/) are the examples, from a first circle to the film: `hello`, `morph`, `text`, `effects` (groups, glow, blur and the camera), `kin` (a character rig built from paths and groups) and `kin-film`. [The gallery](scenes/README.md) shows each one moving, with what it demonstrates. Open any of them with `preview`.

## The editor

Click a shape to inspect its properties at the playhead, scrub on the timeline, zoom the viewport with the wheel, and export with Ctrl+E. `kinetic preview` with no folder reopens the last scene, in the window layout you left.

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

## Layout

| Crate | Role |
|---|---|
| `kinetic-core` | Scene graph, properties, timeline, easing, springs, morphs, text shaping |
| `kinetic-vector` | Paths, tessellation, morphing |
| `kinetic-text` | Reserved; text shaping lives in `kinetic-core` |
| `kinetic-render` | wgpu renderer and effects |
| `kinetic-export` | Frames to video through ffmpeg, or to PNG files |
| `kinetic-reload` | Builds, loads and hot reloads scene crates |
| `kinetic-editor` | Viewport, timeline, inspector, export dialog |
| `kinetic-cli` | `kinetic new`, `preview`, `render`, `bench`, `doctor` |

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains how the pieces fit and why; [docs/MILESTONES.md](docs/MILESTONES.md) is the build log. The [landing page](https://hashimhashmi02.github.io/kinetic-engine/) follows Kin through Old Delhi and lets you scrub the street with your scroll.

## Development

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Render tests compare against golden images on a software adapter. Goldens change only through `cargo xtask bless`. What changed in each release is in [CHANGELOG.md](CHANGELOG.md).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or [MIT](LICENSE-MIT) at your option.

The bundled Poppins font is © The Poppins Project Authors and licensed under the [SIL Open Font License 1.1](crates/kinetic-core/fonts/OFL.txt).
