// Compile MSL shaders into a .metallib at build time using `xcrun`.
//
// No silent failure: every `xcrun` invocation's exit status is asserted, so a
// broken Xcode toolchain / missing Metal compiler fails the build loudly
// instead of shipping a stale or empty metallib.
//
// Copied unchanged from spike-02-metal-draw/build.rs (see that spike's
// notes.md for the "Metal Toolchain component missing" sandbox caveat this
// spike inherits verbatim).
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=shaders/vertex.metal");
    println!("cargo:rerun-if-changed=shaders/fragment.metal");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR unset by cargo"));
    let vertex_air = out_dir.join("vertex.air");
    let fragment_air = out_dir.join("fragment.air");
    let metallib = out_dir.join("default.metallib");

    let status = Command::new("xcrun")
        .args(["-sdk", "macosx", "metal", "-c", "shaders/vertex.metal", "-o"])
        .arg(&vertex_air)
        .status()
        .expect("failed to spawn `xcrun -sdk macosx metal` for vertex.metal — is Xcode / CLT installed?");
    assert!(
        status.success(),
        "vertex.metal compile failed (xcrun exit status: {status})"
    );

    let status = Command::new("xcrun")
        .args([
            "-sdk",
            "macosx",
            "metal",
            "-c",
            "shaders/fragment.metal",
            "-o",
        ])
        .arg(&fragment_air)
        .status()
        .expect("failed to spawn `xcrun -sdk macosx metal` for fragment.metal — is Xcode / CLT installed?");
    assert!(
        status.success(),
        "fragment.metal compile failed (xcrun exit status: {status})"
    );

    let status = Command::new("xcrun")
        .args(["-sdk", "macosx", "metallib"])
        .arg(&vertex_air)
        .arg(&fragment_air)
        .arg("-o")
        .arg(&metallib)
        .status()
        .expect("failed to spawn `xcrun -sdk macosx metallib`");
    assert!(
        status.success(),
        "metallib link failed (xcrun exit status: {status})"
    );
}
