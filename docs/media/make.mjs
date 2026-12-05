// Renders the README's GIFs from the example scenes, with the engine itself.
//
//   node docs/media/make.mjs [name ...]   # from the repository root; needs cargo and ffmpeg
//
// Each GIF is drawn from PNG frames at its own size and rate, so nothing is encoded twice.
// The GIFs are committed; rerun this when a scene they show changes.

import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const media = dirname(fileURLToPath(import.meta.url));
const root = resolve(media, "..", "..");

// What each GIF shows: a scene, its size, frame rate, and the stretch of time it covers.
const GIFS = {
  "kin-film": { scene: "scenes/kin-film", size: "560x315", fps: 15, range: "12.0..16.4" },
  hello: { scene: "scenes/hello", size: "480x270", fps: 15 },
  morph: { scene: "scenes/morph", size: "480x270", fps: 15 },
  text: { scene: "scenes/text", size: "480x270", fps: 15 },
  kin: { scene: "scenes/kin", size: "480x270", fps: 15, range: "0..9" },
  effects: { scene: "scenes/effects", size: "432x243", fps: 12 },
};

const run = (program, args) => execFileSync(program, args, { cwd: root, stdio: "inherit" });
const wanted = process.argv.slice(2);
const names = wanted.length ? wanted : Object.keys(GIFS);
mkdirSync(media, { recursive: true });

for (const name of names) {
  const gif = GIFS[name];
  if (!gif) {
    console.error(`no GIF named ${name}; known: ${Object.keys(GIFS).join(", ")}`);
    process.exit(2);
  }
  const frames = mkdtempSync(join(tmpdir(), `kinetic-${name}-`));
  const range = gif.range ? ["--range", gif.range] : [];
  run("cargo", [
    "run", "--release", "-q", "-p", "kinetic-cli", "--", "render", gif.scene,
    "--frames", frames, "--size", gif.size, "--fps", String(gif.fps), ...range,
  ]);
  const first = readdirSync(frames).filter((f) => f.endsWith(".png")).sort()[0];
  const start = Number(first.match(/(\d+)/)[1]);
  // One palette for the whole clip, built from what changes, with an ordered dither so
  // the flat paper colours do not crawl from frame to frame.
  run("ffmpeg", [
    "-v", "error", "-y", "-framerate", String(gif.fps), "-start_number", String(start),
    "-i", join(frames, "frame_%05d.png"),
    "-vf", "split[a][b];[a]palettegen=stats_mode=diff:max_colors=160[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle",
    "-loop", "0", join(media, `${name}.gif`),
  ]);
  rmSync(frames, { recursive: true, force: true });
  console.log(`wrote docs/media/${name}.gif`);
}
