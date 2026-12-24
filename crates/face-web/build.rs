//! In a release build, builds the tab (`harness-face-tab`) for `wasm32`, for the page to run,
//! and builds the page (`page`), listing its files and the tab for the face
//! to build in.
//!
//! A debug build has neither: it serves them from disk (`dev/drive.mjs`), and
//! the two take longer than all the rest of a `cargo clippy` or `cargo check`.
//!
//! The tab is a cargo of its own, into a target directory of its own under
//! `OUT_DIR`, so it never waits on the lock of the build that runs this
//! script.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("PROFILE").expect("cargo sets PROFILE") != "release" {
        std::fs::write(out.join("page.rs"), "&[]").expect("OUT_DIR is writable");
        return;
    }
    let tab = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../face-tab");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let target = out.join("tab");
    let status = Command::new(cargo)
        .args([
            "build",
            "--locked",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
        ])
        .arg("--manifest-path")
        .arg(tab.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        // Small, since every tab downloads it.
        .env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "s")
        .env("CARGO_PROFILE_RELEASE_LTO", "true")
        .env("CARGO_PROFILE_RELEASE_CODEGEN_UNITS", "1")
        .env("CARGO_PROFILE_RELEASE_PANIC", "abort")
        .env("CARGO_PROFILE_RELEASE_STRIP", "true")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .status()
        .expect("cargo runs");
    assert!(
        status.success(),
        "building the tab for wasm32 failed: cargo's errors are above"
    );
    let wasm = target.join("wasm32-unknown-unknown/release/harness_face_tab.wasm");
    page(&out, &wasm);
    println!("cargo::rerun-if-changed=../face-tab/src");
    println!("cargo::rerun-if-changed=../core/src");
    println!("cargo::rerun-if-changed=../substrate/src");
}

/// The page, built by `page.mjs` (its packages installed, then
/// `rollup.config.mjs` over `src/page`) into `OUT_DIR/page`, listed as
/// `&[(&str, &[u8])]` of name and bytes, so a new file is built in without
/// naming it anywhere else, with the tab beside them as `tab.wasm`.
fn page(out: &Path, tab: &Path) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for watched in [
        "src/page",
        "page.mjs",
        "rollup.config.mjs",
        "../../package.json",
        "../../package-lock.json",
        "../../.npmrc",
    ] {
        println!("cargo::rerun-if-changed={watched}");
    }
    let built = out.join("page");
    let output = Command::new("node")
        .arg(dir.join("page.mjs"))
        .arg("build")
        .arg(&built)
        .env_remove("PAGE_DEV")
        .output()
        .unwrap_or_else(|e| {
            panic!("the page's build needs node (20 or later) and npm on PATH: {e}")
        });
    assert!(
        output.status.success(),
        "building the page failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    std::fs::copy(tab, built.join("tab.wasm")).expect("the tab's wasm was built");
    let mut names: Vec<String> = std::fs::read_dir(&built)
        .expect("the page's build wrote OUT_DIR/page")
        .map(|e| {
            e.expect("OUT_DIR/page is readable")
                .file_name()
                .into_string()
                .expect("UTF-8 names")
        })
        .collect();
    names.sort();
    let entries: String = names
        .iter()
        .map(|n| format!("    ({n:?}, include_bytes!({:?})),\n", built.join(n)))
        .collect();
    std::fs::write(out.join("page.rs"), format!("&[\n{entries}]\n")).expect("OUT_DIR is writable");
}
