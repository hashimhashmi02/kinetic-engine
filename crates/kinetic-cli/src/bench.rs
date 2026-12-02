//! `kinetic bench`: how long each frame of a scene takes to draw, as a preview draws it.

use std::path::PathBuf;

use kinetic_export::{AdapterChoice, Export, Frames, Gpu};

use crate::render::{load_scene, parse_size};

pub const USAGE: &str = "usage: kinetic bench <scene-dir> [--size <W>x<H>] [--fps <rate>]

Draws every frame of the scene without saving it, the way the editor's preview does, and
reports milliseconds per frame. Build with --release for numbers worth comparing.

options:
  --size <W>x<H>  frame size in pixels (default 1920x1080)
  --fps <rate>    frames per second to step through the scene (default 60)";

/// What `kinetic bench` was asked to do.
#[derive(Debug, Clone, PartialEq)]
pub struct BenchArgs {
    pub scene: PathBuf,
    pub size: (u32, u32),
    pub fps: f64,
}

/// Reads the arguments that follow `kinetic bench`.
pub fn parse(args: &[&str]) -> Result<BenchArgs, String> {
    let (mut scene, mut size, mut fps) = (None, (1920, 1080), 60.0);
    let mut rest = args.iter();
    while let Some(&arg) = rest.next() {
        let mut value = || rest.next().copied().ok_or_else(|| format!("{arg} needs a value"));
        match arg {
            "--size" => size = parse_size(value()?)?,
            "--fps" => {
                let text = value()?;
                fps = text.parse().map_err(|_| format!("--fps {text} is not a valid number"))?;
            }
            flag if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown option {flag}"))
            }
            path if scene.is_none() => scene = Some(PathBuf::from(path)),
            extra => return Err(format!("unexpected argument {extra}")),
        }
    }
    let scene =
        scene.ok_or("bench needs a scene directory, for example: kinetic bench scenes/hello")?;
    Ok(BenchArgs { scene, size, fps })
}

/// Runs `kinetic bench` and prints the report.
pub fn run(args: &BenchArgs) -> Result<(), String> {
    let timeline = load_scene(&args.scene)?;
    let frames = Frames::new(timeline.duration, args.fps).map_err(|e| e.to_string())?;
    let (w, h) = args.size;
    let export = Export::new(&timeline, frames, w, h).map_err(|e| e.to_string())?;
    let gpu = Gpu::headless(AdapterChoice::from_env()).map_err(|e| e.to_string())?;
    eprintln!("drawing {} frames at {w}x{h} on {}", frames.len(), gpu.adapter_name);
    let bench = export.bench(&gpu).map_err(|e| e.to_string())?;
    let (mean, p95, worst) = bench.total_ms();
    let (cpu_mean, cpu_p95, cpu_worst) = bench.cpu_ms();
    println!("first frame {:.2} ms, building pipelines and targets", bench.first_ms());
    println!(
        "{}",
        report(mean, p95, worst, (cpu_mean, cpu_p95, cpu_worst), cfg!(debug_assertions))
    );
    Ok(())
}

/// The printed report. A frame budget of 1000/60 ms is met when 95% of frames fit in it.
pub fn report(mean: f64, p95: f64, worst: f64, cpu: (f64, f64, f64), debug: bool) -> String {
    let budget = 1000.0 / 60.0;
    let verdict = if p95 <= budget { "yes" } else { "no" };
    let mut out = format!(
        "per frame   mean {mean:6.2} ms   p95 {p95:6.2} ms   worst {worst:6.2} ms   ({:.0} fps)\n\
         cpu part    mean {:6.2} ms   p95 {:6.2} ms   worst {:6.2} ms\n\
         holds 60 fps: {verdict} (95% of frames under {budget:.1} ms)",
        1000.0 / mean.max(1e-9),
        cpu.0,
        cpu.1,
        cpu.2,
    );
    if debug {
        out += "\nthis is a debug build; run `cargo run --release -p kinetic-cli -- bench ...` for real numbers";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_1080p_at_60() {
        let args = parse(&["scenes/hello"]).expect("parses");
        assert_eq!((args.size, args.fps), ((1920, 1080), 60.0));
        let args = parse(&["s", "--size", "1280x720", "--fps", "30"]).expect("parses");
        assert_eq!((args.size, args.fps), ((1280, 720), 30.0));
        assert!(parse(&[]).is_err());
        assert!(parse(&["s", "--fast"]).is_err());
    }

    #[test]
    fn the_report_judges_the_95th_percentile() {
        let fast = report(4.0, 6.0, 30.0, (1.0, 2.0, 3.0), false);
        assert!(fast.contains("holds 60 fps: yes") && fast.contains("(250 fps)"), "{fast}");
        let slow = report(12.0, 18.0, 20.0, (1.0, 2.0, 3.0), true);
        assert!(slow.contains("holds 60 fps: no") && slow.contains("debug build"), "{slow}");
    }
}
