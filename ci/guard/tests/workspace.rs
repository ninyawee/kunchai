//! The rules, run on the tree as it is.

use std::fs;

fn read(path: &str) -> String {
    fs::read_to_string(guard::root().join(path))
        .unwrap_or_else(|e| panic!("CAUSE: cannot read {path}: {e}"))
}

#[test]
fn only_the_ffi_crate_opts_out_of_the_workspace_lints() {
    let manifests = guard::crate_manifests();
    for wanted in [guard::UNSAFE_CRATE, guard::CORE_CRATE, "ci/guard"] {
        assert!(
            manifests.iter().any(|(dir, _)| dir == wanted),
            "CAUSE: {wanted}/Cargo.toml was not found; the guard names that crate."
        );
    }
    for (dir, manifest) in &manifests {
        if let Err(cause) = guard::check_lints(dir, manifest) {
            panic!("{cause}");
        }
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
    let manifest = read(&format!("{}/Cargo.toml", guard::CORE_CRATE));
    if let Err(cause) = guard::check_core_has_no_dependencies(&manifest) {
        panic!("{cause}");
    }
}

#[test]
fn the_core_does_no_io() {
    let files = guard::rust_files(&guard::root().join(guard::CORE_CRATE).join("src"));
    assert!(
        !files.is_empty(),
        "CAUSE: no source found in crates/core/src."
    );
    for (file, source) in files {
        if let Err(cause) = guard::check_core_source(&file, &source) {
            panic!("{cause}");
        }
    }
}

#[test]
fn no_crate_compiles_data_in() {
    for (dir, _) in guard::crate_manifests() {
        for (file, source) in guard::rust_files(&guard::root().join(&dir).join("src")) {
            if let Err(cause) = guard::check_no_bytes_compiled_in(&file, &source) {
                panic!("{cause}");
            }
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
    assert!(
        !files.is_empty(),
        "CAUSE: data/sources holds no snapshot, so no lexicon can be built."
    );
    if let Err(cause) = guard::check_sources_recorded(&files, &read("data/SOURCES.md")) {
        panic!("{cause}");
    }
}
