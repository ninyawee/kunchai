//! The repo's rules as functions over file text, so each can be run on the real tree
//! (`tests/workspace.rs`) and on a case built to break it (`tests/break_it.rs`).
//!
//! A refusal is a `CAUSE:` line that names what broke and where the rule is written.

use std::fs;
use std::path::{Path, PathBuf};

/// The one crate allowed to write `unsafe`, because a C ABI cannot be written without it.
pub const UNSAFE_CRATE: &str = "ffi";

/// The repository root, found from this crate's manifest directory.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

/// The lines of one `[section]` of a TOML file, without comments or blank lines.
pub fn section<'a>(toml: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut lines = Vec::new();
    for line in toml.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == header;
        } else if inside && !line.is_empty() && !line.starts_with('#') {
            lines.push(line);
        }
    }
    lines
}

/// True when a crate manifest takes the workspace lints, `unsafe_code = "forbid"` among them.
pub fn inherits_workspace_lints(manifest: &str) -> bool {
    section(manifest, "lints")
        .iter()
        .any(|line| line.replace(' ', "") == "workspace=true")
}

/// Rule: every crate takes the workspace lints, except `crates/ffi`, which must not pretend to.
pub fn check_lints(crate_dir: &str, manifest: &str) -> Result<(), String> {
    let inherits = inherits_workspace_lints(manifest);
    match (crate_dir == UNSAFE_CRATE, inherits) {
        (false, true) | (true, false) => Ok(()),
        (false, false) => Err(format!(
            "CAUSE: crates/{crate_dir}/Cargo.toml does not set `[lints] workspace = true`, so `unsafe` is no longer forbidden there. Only crates/{UNSAFE_CRATE} may opt out (REPO.md, Rules)."
        )),
        (true, true) => Err(format!(
            "CAUSE: crates/{UNSAFE_CRATE}/Cargo.toml inherits the workspace lints, which forbid the `unsafe` a C ABI needs. It keeps its own `[lints.rust]` table (REPO.md, Rules)."
        )),
    }
}

/// Rule: the core crate depends on nothing, so nothing can pull I/O or a platform into it.
pub fn check_core_has_no_dependencies(manifest: &str) -> Result<(), String> {
    for name in ["dependencies", "build-dependencies"] {
        if let Some(line) = section(manifest, name).first() {
            return Err(format!(
                "CAUSE: crates/core/Cargo.toml names a dependency (`{line}`). The core depends on nothing (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

/// What the core may not touch: each would stop it building for the browser or make it do I/O.
pub const HOST_ONLY: &[&str] = &[
    "std::fs",
    "std::net",
    "std::thread",
    "std::process",
    "std::env",
    "std::time",
    "std::io",
    "std::os",
    "std::path",
    "std::sync::mpsc",
];

/// Rule: the core does no I/O and asks the host for nothing. Returns the first offence.
pub fn check_core_source(file: &str, source: &str) -> Result<(), String> {
    for (number, line) in source.lines().enumerate() {
        let code = line.split("//").next().unwrap_or("");
        for forbidden in HOST_ONLY {
            if code.contains(forbidden) {
                return Err(format!(
                    "CAUSE: {file}:{} uses `{forbidden}`. The core does no I/O and must build for wasm32-unknown-unknown; the host does this and passes the result in (REPO.md, Rules).",
                    number + 1
                ));
            }
        }
    }
    Ok(())
}

/// The `channel = "..."` of a rust-toolchain.toml.
pub fn toolchain_channel(toolchain: &str) -> Option<String> {
    section(toolchain, "toolchain").iter().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "channel").then(|| value.trim().trim_matches('"').to_string())
    })
}

/// Rule: CI installs the toolchain the repo pins.
pub fn check_ci_toolchain(toolchain: &str, workflow: &str) -> Result<(), String> {
    let channel = toolchain_channel(toolchain)
        .ok_or("CAUSE: rust-toolchain.toml has no `channel` under `[toolchain]`.".to_string())?;
    let wanted = format!("toolchain: \"{channel}\"");
    if workflow.contains(&wanted) {
        Ok(())
    } else {
        Err(format!(
            "CAUSE: .github/workflows/ci.yml does not install Rust {channel}, the channel rust-toolchain.toml pins. It must contain `{wanted}`."
        ))
    }
}

/// Rule: every data snapshot is recorded with its origin and licence.
pub fn check_sources_recorded(files: &[String], sources_md: &str) -> Result<(), String> {
    for file in files {
        if !sources_md.contains(&format!("`{file}`")) {
            return Err(format!(
                "CAUSE: data/sources/{file} is not recorded in data/SOURCES.md. Every snapshot is listed there as `{file}` with its origin, date, SHA-256 and licence (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

/// Every `.rs` file under `dir`, with its path relative to the repo root.
pub fn rust_files(dir: &Path) -> Vec<(String, String)> {
    let root = root();
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(&next).expect("readable directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let shown = path
                    .strip_prefix(&root)
                    .unwrap_or(&path)
                    .display()
                    .to_string();
                found.push((shown, fs::read_to_string(&path).expect("readable source")));
            }
        }
    }
    found.sort();
    found
}
