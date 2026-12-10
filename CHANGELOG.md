# Changelog

## Unreleased

- The preview plays a scene's soundtrack in time with the playhead, at any speed, fading in and out so seeks and loops never click. A Sound toggle (or M) mutes it, and the choice is remembered. On Linux, building now needs the ALSA headers (`libasound2-dev`).
- The editor's export dialog puts the soundtrack under videos, as `kinetic render` does; a Sound checkbox leaves it out.
- `kinetic-export` gains `decode_audio` and `Samples`, which read any sound ffmpeg opens as stereo samples at a chosen rate.

## 1.1.0

- Scenes can name a soundtrack with `Scene::set_soundtrack`, a path relative to the scene crate. `kinetic render` mixes it into videos as AAC, cut or padded to the frames, and a `--range` render hears its own stretch. `--audio <file>` replaces it and `--no-audio` leaves the video silent. The timeline format gains an optional `soundtrack` field; older timelines still load.
- `kinetic-export` gains `Soundtrack`, `Encoder::spawn_with_soundtrack` and `Writer::open_with_soundtrack`; `Encoder::spawn` and `Writer::open` still make silent videos.
- *Kin's First Kite* has a soundtrack: a sitar track by Kevin MacLeod cut to the picture at bar lines, with real recordings of the roof, the wind, the kites and the string. Credits are in `scenes/kin-film/audio/CREDITS.md`.

## 1.0.1

- Releases now come with a prebuilt `kinetic` binary for Windows (x86_64), Linux (x86_64) and macOS (Apple silicon and Intel), each with a SHA-256 sum. Scenes are still Rust crates, so you need stable Rust to build them; see "Without a clone" in the README.
- `kinetic new` outside a checkout pins `kinetic-core` to the tag of the binary's own version, so scenes made with a released binary always match the timeline format and library ABI it reads. In 1.0.0 it followed the default branch.

## 1.0.0

The first release. Kinetic is a native motion engine: you write a scene in Rust, it compiles to a timeline, and every frame is a pure function of time. The editor reloads the scene as you save, the timeline scrubs in both directions, and `kinetic render` writes the same frames to MP4 or PNG.

It ships with *Kin's First Kite*, a forty-one second short made entirely in Kinetic. Render it from a fresh clone with:

```bash
cargo run -p kinetic-cli -- render scenes/kin-film
```

### Writing scenes

- A `Scene` builder with a cursor: `play`, `parallel`, `sequence`, `stagger`, `wait`, and `branch` for beats that run side by side.
- Typed handles (`Handle<Circle>`, `Handle<Text>`, ...) whose actions move, scale, rotate, fade, recolour, trim, blur, glow and morph.
- The full easing set (sine to bounce, in, out and in-out), CSS-style cubic beziers, and springs solved in closed form with a settle time, so they scrub and export like any easing.
- Groups with inherited transform and opacity, an animated camera (pan, zoom, rotate), image nodes (PNG, JPEG), and linear and radial gradients.
- Timelines serialise with `serde`; evaluating one never reads the clock, unseeded randomness or hash-map order.

### Paths, morphing and text

- Circles, rects, rounded rects, polygons, stars, lines and arbitrary paths, including SVG path data.
- Strokes with widths, caps and joins, and a `trim` property for draw-on effects.
- Morphing between any two shapes: arc-length resampling, winding and start-point alignment, subpath pairing, and shapes that grow from or shrink to a point. Morphs are prepared once, at build time.
- Text shaped with rustybuzz from a bundled font (Poppins, OFL), turned into paths, with a handle per glyph for staggers and a `text_to` morph between strings.

### Rendering and export

- A wgpu renderer with 4x MSAA, linear-light blending and premultiplied alpha.
- A post stack with Gaussian blur, glow and motion blur by sub-frame accumulation.
- `kinetic render` to H.264 through ffmpeg or to a PNG sequence, with `--fps`, `--size`, `--crf` and `--range`, a progress bar and an ETA. With no output named it writes `out/<scene>.mp4`. Frames are taken at `frame / fps`, never accumulated, and two renders on the same machine are byte-identical.
- Golden image tests on a software adapter; goldens change only through `cargo xtask bless`.

### The editor

- `kinetic preview` opens a scene crate and rebuilds it in the background on save. The new timeline swaps in without a restart, keeping the playhead and play state; a failed build shows its error while the last good timeline keeps playing.
- A track view with zoom and pan, playback controls with loop, speed and frame stepping, an inspector for the selected node, click-to-select, viewport pan and zoom, safe-area guides, and an export dialog.
- `kinetic new` scaffolds a scene crate; `kinetic doctor` checks Rust, the GPU adapter and ffmpeg.

### Examples and site

- Six example scenes, from `hello` to the film, with a gallery in [`scenes/README.md`](scenes/README.md). `kin-rig` is a shared library crate that turns Kin's poses, which are plain data, into animations.
- A [landing page](https://hashimhashmi02.github.io/kinetic-engine/) that follows Kin through Old Delhi as you scroll, one engine feature per chapter, with the film at the end.
- Every public item is documented, and the README's code compiles as doctests.

### Requirements

Stable Rust, a GPU with Vulkan, Metal or DirectX 12, and `ffmpeg` with libx264 on `PATH` for video (PNG output needs no ffmpeg). Run `cargo run -p kinetic-cli -- doctor` to check.

### Known limits

- Tested on Windows 11 with an NVIDIA GPU, and on Linux in CI with the lavapipe software adapter. macOS should work through Metal but has not been tested.
- Frames are byte-identical across runs on one machine; across different GPUs and drivers they match the goldens within a small per-pixel tolerance.
- Scenes are written in Rust only, and there is no audio: renders are silent.
