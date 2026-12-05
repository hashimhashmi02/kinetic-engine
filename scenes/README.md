# Examples

Every folder here is a scene crate you can open, edit and render. Each is one `scene` function that depends on `kinetic-core` alone; save its `src/lib.rs` while the editor is open and it reloads in place.

```bash
cargo run -p kinetic-cli -- preview scenes/<name>
cargo run -p kinetic-cli -- render scenes/<name> -o out/<name>.mp4
```

They are listed from the simplest to the film.

## hello

![A blue circle grows, crosses the frame turning red and springs to a stop while five bars arrive and tip over](../docs/media/hello.gif)

The first scene: a circle that fades in, grows with an overshoot, crosses the frame changing colour and springs to a stop, while a row of bars arrives one by one and tips over. Start here for `play`, `parallel`, `stagger`, easings, a cubic bezier and closed-form springs.

## morph

![An outline draws itself on, then a circle becomes a square, a kite and a star](../docs/media/morph.gif)

An outline draws itself on with `trim` and fills in, then morphs into a rounded square, a kite on a string and a star before it rolls back into a circle. To the side, a ring closes into a disc and a hexagon's outline chases itself round. Every morph is matched up once, when the scene is built, so scrubbing one costs no more than scrubbing a move.

## text

![Kinetic's letters pop up one by one, then Hello turns into World and into नमस्ते](../docs/media/text.gif)

Text shaped with the bundled font. The title's letters pop up one by one, each glyph its own node; a greeting turns from Hello into World and then into नमस्ते glyph by glyph; a wave runs along the title. Shows `add_text`, `glyphs` and `text_to`.

## effects

![Seven glowing paper lanterns on a wire over a night street swing in a gust, then the camera moves in on one as the city behind blurs](../docs/media/effects.gif)

Lanterns on a wire at night. Each lantern is a group that swings about the point it hangs from. They light one by one with a glow, a gust swings them under motion blur, and the camera moves in on one while the city behind is blurred, then pulls back out on a spring. The title rides inside the camera, so it stays put on screen. Shows groups, gradients, `glow_to`, `blur_to`, `set_motion_blur` and the camera.

## kin

![Kin, a paper cut-out kid with a red kite on their back, steps through hero, point, run, fly and squat poses](../docs/media/kin.gif)

Kin, the paper cut-out character from the landing page, rebuilt from Kinetic paths and groups. The scene steps through the poses and faces of the design sheet, blinking now and then. The puppet itself lives in [`kin-rig`](kin-rig/), a plain library crate that scenes share: a pose is data, and `Kin::pose` turns it into one action that moves every joint.

## kin-film

![Kin throws a red kite into the dusk sky over the old city's rooftops](../docs/media/kin-film.gif)

Kin's First Kite, a forty-one second short. A paper theatre of the old city's rooftops rises out of the dark at dusk; Kin runs onto the roof, throws the red kite into the wind, wins a kite fight as night falls and the windows and bulbs light up, and waves before the end titles. Each beat is a function at its own time, written with `branch`. The kites bob and tumble and their strings run from Kin's moving hand, so they are written as functions of time, sampled from a build of the performance and added back as tracks ([`kites.rs`](kin-film/src/kites.rs)). It renders in a few minutes with eight-sample motion blur; [watch it on the landing page](https://hashimhashmi02.github.io/kinetic-engine/#film).
