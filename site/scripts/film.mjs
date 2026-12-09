// Renders Kin's First Kite with the engine and prepares it for the page: a web encode at
// public/film/kin-film.mp4 and a poster frame at public/film/kin-film.webp.
//
//   node scripts/film.mjs          # from site/; needs cargo and ffmpeg on the PATH
//
// The full-quality render goes to out/kin-film.mp4 at the repository root (not committed).
// The page's copies are committed; rerun this when scenes/kin-film changes.

import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const site = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const root = resolve(site, "..");
const master = join(root, "out", "kin-film.mp4");
const film = join(site, "public", "film");
// The moment the poster shows: the two kites' strings crossing in the fight.
const POSTER_AT = 22.9;

const run = (program, args, cwd = root) => execFileSync(program, args, { cwd, stdio: "inherit" });

mkdirSync(dirname(master), { recursive: true });
mkdirSync(film, { recursive: true });

run("cargo", ["run", "--release", "-p", "kinetic-cli", "--", "render", "scenes/kin-film", "-o", master]);

// Flat paper colours compress well with x264's animation tuning; faststart puts the index
// first so the browser can begin playing before the whole file arrives. The soundtrack is
// copied as it is: the render already encoded it to AAC.
run("ffmpeg", [
  "-v", "error", "-y", "-i", master,
  "-c:v", "libx264", "-preset", "slow", "-tune", "animation", "-crf", "23",
  "-pix_fmt", "yuv420p", "-movflags", "+faststart", "-c:a", "copy",
  join(film, "kin-film.mp4"),
]);
run("ffmpeg", [
  "-v", "error", "-y", "-ss", String(POSTER_AT), "-i", master,
  "-frames:v", "1", "-c:v", "libwebp", "-quality", "82",
  join(film, "kin-film.webp"),
]);
console.log(`wrote ${join(film, "kin-film.mp4")} and its poster`);
