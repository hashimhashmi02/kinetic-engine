//! Command line entry point: preview, render, new, doctor.

mod bench;
mod doctor;
mod new;
mod render;

use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "usage: kinetic <command>

commands:
  bench <scene-dir>     time each frame of a scene at 1080p, as the preview draws it
  doctor                check ffmpeg, the GPU and the Rust toolchain
  new <scene-dir>       create a scene crate
  preview [scene-dir]   open a scene crate and reload it on every save; without a
                        folder, reopen the last one
  render <scene-dir>    export a scene crate to a video; see kinetic render --help
  version               print the version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["preview", dir] => match kinetic_editor::run_scene(Path::new(dir)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("kinetic: {error}");
                ExitCode::FAILURE
            }
        },
        ["new", dir] => match new::create(Path::new(dir)) {
            Ok(made) => {
                println!("created {}\n\nnext: kinetic preview {dir}", made.display());
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("kinetic: {error}");
                ExitCode::FAILURE
            }
        },
        ["render", "--help" | "-h"] => {
            println!("{}", render::USAGE);
            ExitCode::SUCCESS
        }
        ["render", rest @ ..] => match render::parse(rest).and_then(|args| render::run(&args)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("kinetic: {error}");
                ExitCode::FAILURE
            }
        },
        ["preview"] => match kinetic_editor::last_scene() {
            // No folder given: open the scene opened last time.
            Some(dir) => match kinetic_editor::run_scene(&dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("kinetic: {error}");
                    ExitCode::FAILURE
                }
            },
            None => {
                eprintln!(
                    "kinetic: preview needs a scene directory, for example: kinetic preview \
                     scenes/hello (with none given it reopens the last scene, but there is none)"
                );
                ExitCode::FAILURE
            }
        },
        ["bench", "--help" | "-h"] => {
            println!("{}", bench::USAGE);
            ExitCode::SUCCESS
        }
        ["bench", rest @ ..] => match bench::parse(rest).and_then(|args| bench::run(&args)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("kinetic: {error}");
                ExitCode::FAILURE
            }
        },
        ["doctor"] => {
            let (text, healthy) = doctor::report(&doctor::checks());
            println!("{text}");
            if healthy {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        ["version" | "--version" | "-V"] => {
            println!("kinetic {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        ["help" | "--help" | "-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::FAILURE
        }
    }
}
