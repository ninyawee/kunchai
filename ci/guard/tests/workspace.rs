//! The rules, run on the tree as it is.

use std::fs;

fn read(path: &str) -> String {
    fs::read_to_string(guard::root().join(path))
        .unwrap_or_else(|e| panic!("CAUSE: cannot read {path}: {e}"))
}

fn pass(result: Result<(), String>) {
    if let Err(cause) = result {
        panic!("{cause}");
    }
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
        pass(guard::check_lints(dir, manifest));
    }
}

#[test]
fn the_workspace_forbids_unsafe() {
    pass(guard::check_workspace_forbids_unsafe(&read("Cargo.toml")));
}

#[test]
fn no_cargo_config_changes_the_compiler() {
    for (file, text) in guard::cargo_configs() {
        pass(guard::check_cargo_config(&file, &text));
    }
}

#[test]
fn the_core_depends_on_nothing() {
    let core = guard::root().join(guard::CORE_CRATE);
    pass(guard::check_core_manifest(&read(&format!(
        "{}/Cargo.toml",
        guard::CORE_CRATE
    ))));
    let files: Vec<String> = fs::read_dir(core)
        .expect("crates/core")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect();
    pass(guard::check_core_files(&files));
}

#[test]
fn the_core_does_no_io() {
    pass(guard::check_core_is_no_std(&read(&format!(
        "{}/src/lib.rs",
        guard::CORE_CRATE
    ))));
    let files = guard::rust_files(&guard::root().join(guard::CORE_CRATE).join("src"));
    assert!(
        !files.is_empty(),
        "CAUSE: no source found in crates/core/src."
    );
    for (file, source) in files {
        pass(guard::check_core_source(&file, &source));
    }
}

#[test]
fn no_crate_compiles_a_file_in() {
    for (dir, _) in guard::crate_manifests() {
        let dir = guard::root().join(&dir);
        let mut files = guard::rust_files(&dir.join("src"));
        if let Ok(script) = fs::read_to_string(dir.join("build.rs")) {
            files.push((dir.join("build.rs").display().to_string(), script));
        }
        for (file, source) in files {
            pass(guard::check_no_file_compiled_in(&file, &source));
        }
    }
}

#[test]
fn ci_installs_the_pinned_toolchain() {
    pass(guard::check_ci_toolchain(
        &read("rust-toolchain.toml"),
        &read(".github/workflows/ci.yml"),
    ));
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
    files.sort();
    assert!(
        !files.is_empty(),
        "CAUSE: data/sources holds no snapshot, so no lexicon can be built."
    );
    pass(guard::check_sources_recorded(
        &files,
        &read("data/SOURCES.md"),
    ));
}
