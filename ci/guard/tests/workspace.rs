//! The rules, run on the tree as it is.

use std::fs;

fn read(path: &str) -> String {
    fs::read_to_string(guard::root().join(path))
        .unwrap_or_else(|e| panic!("CAUSE: cannot read {path}: {e}"))
}

#[test]
fn only_the_ffi_crate_opts_out_of_the_workspace_lints() {
    let crates = guard::root().join("crates");
    let mut seen_ffi = false;
    for entry in fs::read_dir(crates).expect("crates/").flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let manifest = entry.path().join("Cargo.toml");
        if !manifest.exists() {
            continue;
        }
        seen_ffi |= name == guard::UNSAFE_CRATE;
        let manifest = fs::read_to_string(manifest).expect("manifest");
        if let Err(cause) = guard::check_lints(&name, &manifest) {
            panic!("{cause}");
        }
    }
    assert!(
        seen_ffi,
        "CAUSE: crates/{} is missing; the guard names it as the one unsafe crate.",
        guard::UNSAFE_CRATE
    );
    if let Err(cause) = guard::check_lints("guard", &read("ci/guard/Cargo.toml")) {
        panic!("{cause}");
    }
}

#[test]
fn the_workspace_forbids_unsafe() {
    let manifest = read("Cargo.toml");
    let lints = guard::section(&manifest, "workspace.lints.rust");
    assert!(
        lints
            .iter()
            .any(|line| line.replace(' ', "") == "unsafe_code=\"forbid\""),
        "CAUSE: the workspace Cargo.toml no longer sets `unsafe_code = \"forbid\"` under [workspace.lints.rust]."
    );
}

#[test]
fn the_core_depends_on_nothing() {
    if let Err(cause) = guard::check_core_has_no_dependencies(&read("crates/core/Cargo.toml")) {
        panic!("{cause}");
    }
}

#[test]
fn the_core_does_no_io() {
    for (file, source) in guard::rust_files(&guard::root().join("crates/core/src")) {
        if let Err(cause) = guard::check_core_source(&file, &source) {
            panic!("{cause}");
        }
    }
}

#[test]
fn ci_installs_the_pinned_toolchain() {
    if let Err(cause) = guard::check_ci_toolchain(
        &read("rust-toolchain.toml"),
        &read(".github/workflows/ci.yml"),
    ) {
        panic!("{cause}");
    }
}

#[test]
fn every_data_snapshot_is_recorded() {
    let dir = guard::root().join("data/sources");
    let mut files: Vec<String> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    files.retain(|name| !name.starts_with('.'));
    files.sort();
    if files.is_empty() {
        return;
    }
    if let Err(cause) = guard::check_sources_recorded(&files, &read("data/SOURCES.md")) {
        panic!("{cause}");
    }
}
