//! `kinetic preview` without a folder reopens the last scene, and says so when there is none.

use std::process::Command;

#[test]
fn preview_alone_explains_itself_when_no_scene_was_opened_before() {
    let config = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("preview-empty-config");
    let _ = std::fs::remove_dir_all(&config);
    let output = Command::new(env!("CARGO_BIN_EXE_kinetic"))
        .arg("preview")
        .env("KINETIC_CONFIG_DIR", &config)
        .output()
        .expect("run kinetic preview");
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("reopens the last scene, but there is none"), "{stderr}");
}
