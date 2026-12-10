//! The editor: a viewport on the scene, its timeline and an inspector.

#![warn(missing_docs)]

mod app;
mod camera;
mod editor;
mod export_dialog;
mod export_job;
mod icons;
mod inspector;
pub mod settings;
mod sound;
mod tracks;
mod transport;
mod viewport;

use std::fmt;

pub use app::{run, run_scene};
pub use settings::last_scene;

/// The preview window could not be opened or lost its graphics device.
#[derive(Debug)]
pub enum EditorError {
    /// The window or its drawing surface could not be created.
    Window(String),
    /// The renderer could not be set up.
    Render(kinetic_render::RenderError),
    /// The scene crate could not be opened or watched.
    Scene(String),
}

impl fmt::Display for EditorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Window(why) => write!(f, "could not open the preview window: {why}"),
            Self::Render(error) => write!(f, "{error}"),
            Self::Scene(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for EditorError {}
