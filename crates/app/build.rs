//! Builds the memory reader for wasm32-unknown-unknown and hands its path to `main.rs`, which
//! embeds it. `cargo run` therefore always runs the reader that is in the tree.
//!
//! Without the `memory` feature there is no reader, and none is built.
//!
//! FISHTALLY_READER_WASM=<path> skips the nested build and embeds that file instead.

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

const TARGET: &str = "wasm32-unknown-unknown";

fn main() {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let embedded = out_dir.join("reader.wasm");

    println!("cargo::rerun-if-env-changed=FISHTALLY_READER_WASM");
    // main.rs reads it with option_env!.
    println!("cargo::rerun-if-env-changed=FISHTALLY_VERSION");
    for watched in ["crates/reader", "crates/fish-data", "data/fish.toml", "Cargo.lock"] {
        println!("cargo::rerun-if-changed={}", root.join(watched).display());
    }

    if env::var_os("CARGO_FEATURE_MEMORY").is_some() {
        let built = match env::var_os("FISHTALLY_READER_WASM") {
            Some(path) => PathBuf::from(path),
            None => build_reader(&root, &out_dir),
        };
        fs::copy(&built, &embedded)
            .unwrap_or_else(|e| panic!("copying the reader from {}: {e}", built.display()));
    }

    embed_icons(&root.join("assets/icons"), &out_dir);

    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        executable_icon(&root.join("assets/app-icon.ico"));
    }
}

/// What Explorer and the taskbar show for the executable, and its name in Task Manager.
#[cfg(windows)]
fn executable_icon(ico: &Path) {
    println!("cargo::rerun-if-changed={}", ico.display());
    winresource::WindowsResource::new()
        .set_icon(ico.to_str().unwrap())
        .set("FileDescription", "Silksong Fish Tally")
        .set("ProductName", "Silksong Fish Tally")
        .compile()
        .expect("the Windows SDK's resource compiler runs");
}

/// Writes `icons.rs`: every PNG in assets/icons as `(file stem, bytes)`, for `icons.rs` to
/// match against fish names.
fn embed_icons(dir: &Path, out_dir: &Path) {
    println!("cargo::rerun-if-changed={}", dir.display());
    let mut pngs: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| Some(e.ok()?.path())).collect())
        .unwrap_or_default();
    pngs.retain(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")));
    pngs.sort();

    let mut code = String::from("pub static EMBEDDED: &[(&str, &[u8])] = &[\n");
    for png in pngs {
        let stem = png.file_stem().unwrap().to_str().expect("icon names are UTF-8");
        let path = png.canonicalize().unwrap();
        code += &format!("    ({stem:?}, include_bytes!({:?})),\n", path.to_str().unwrap());
    }
    code += "];\n";
    fs::write(out_dir.join("icons.rs"), code).unwrap();
}

fn build_reader(root: &Path, out_dir: &Path) -> PathBuf {
    // Its own target dir: the outer cargo holds the lock on the real one for as long as this
    // script runs.
    let target_dir = out_dir.join("reader-target");
    let mut cargo = Command::new(env::var_os("CARGO").unwrap());
    cargo
        .current_dir(root)
        .args(["build", "--release", "--package", "fishtally-reader", "--target", TARGET])
        .arg("--target-dir")
        .arg(&target_dir)
        // The outer build's flags are for the host, not for wasm.
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_BUILD_TARGET");
    if env::var_os("CARGO_NET_OFFLINE").is_some_and(|v| v == "true") {
        cargo.arg("--offline");
    }
    let status = cargo.status().expect("cargo runs");
    assert!(
        status.success(),
        "building the memory reader failed. It needs the wasm target: \
         `rustup target add {TARGET}` (rust-toolchain.toml installs it for rustup users)."
    );
    target_dir.join(TARGET).join("release").join("fishtally_reader.wasm")
}
