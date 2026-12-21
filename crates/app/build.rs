//! Builds the memory reader for wasm32-unknown-unknown and hands its path to `main.rs`, which
//! embeds it. `cargo run` therefore always runs the reader that is in the tree.
//!
//! Without the `memory` feature there is no reader, and none is built.
//!
//! FISHSPLIT_READER_WASM=<path> skips the nested build and embeds that file instead.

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

    println!("cargo::rerun-if-env-changed=FISHSPLIT_READER_WASM");
    // Only the Windows executable carries it as a property.
    #[cfg_attr(not(windows), expect(unused_variables))]
    let version = version(&root.join("Build.props"));
    for watched in ["crates/reader", "crates/fish-data", "data/fish.toml", "Cargo.lock"] {
        println!("cargo::rerun-if-changed={}", root.join(watched).display());
    }

    if env::var_os("CARGO_FEATURE_MEMORY").is_some() {
        let built = match env::var_os("FISHSPLIT_READER_WASM") {
            Some(path) => PathBuf::from(path),
            None => build_reader(&root, &out_dir),
        };
        fs::copy(&built, &embedded)
            .unwrap_or_else(|e| panic!("copying the reader from {}: {e}", built.display()));
    }

    embed_icons(&root.join("assets/icons"), &out_dir);

    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        executable_icon(&root.join("assets/app-icon.ico"), &version);
    }
}

/// Hands main.rs the version and build date from Build.props, and returns the plain version.
/// FISHSPLIT_VERSION replaces the version shown (CI: "<version>-ci.<run>+<sha>").
fn version(props: &Path) -> String {
    println!("cargo::rerun-if-changed={}", props.display());
    println!("cargo::rerun-if-env-changed=FISHSPLIT_VERSION");
    let mut text = fs::read_to_string(props).expect("Build.props is at the repository's root");
    // A comment may name an element.
    while let Some(from) = text.find("<!--") {
        let to = text[from..].find("-->").map_or(text.len(), |n| from + n + 3);
        text.replace_range(from..to, "");
    }
    let prop = |name: &str| {
        let (open, close) = (format!("<{name}>"), format!("</{name}>"));
        let from = text.find(&open).unwrap_or_else(|| panic!("Build.props has no {open}"));
        let rest = &text[from + open.len()..];
        rest[..rest.find(&close).expect("the element is closed")].trim().to_owned()
    };
    let version = prop("Version");
    let shown = env::var("FISHSPLIT_VERSION").unwrap_or_else(|_| version.clone());
    let date = Some(prop("BuildDate")).filter(|d| !d.is_empty()).unwrap_or_else(today);
    println!("cargo::rustc-env=FISHSPLIT_VERSION={shown}");
    println!("cargo::rustc-env=FISHSPLIT_BUILD_DATE={date}");
    version
}

/// Today's date in UTC as 2026-12-21 (days since 1970 to a civil date, after Howard Hinnant).
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// What Explorer and the taskbar show for the executable, and its name in Task Manager.
#[cfg(windows)]
fn executable_icon(ico: &Path, version: &str) {
    println!("cargo::rerun-if-changed={}", ico.display());
    let mut parts = version.split('.').map(|n| n.parse::<u64>().unwrap_or(0));
    let mut part = || parts.next().unwrap_or(0);
    let number = part() << 48 | part() << 32 | part() << 16;
    winresource::WindowsResource::new()
        .set_icon(ico.to_str().unwrap())
        .set("FileVersion", version)
        .set("ProductVersion", version)
        .set_version_info(winresource::VersionInfo::FILEVERSION, number)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, number)
        .set("FileDescription", "FishSplit")
        .set("ProductName", "FishSplit")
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
        .args(["build", "--release", "--package", "fishsplit-reader", "--target", TARGET])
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
    target_dir.join(TARGET).join("release").join("fishsplit_reader.wasm")
}
