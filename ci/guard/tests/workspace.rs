//! The rules, run on the tree as it is.

use guard::read;

fn pass(result: Result<(), String>) {
    if let Err(cause) = result {
        panic!("{cause}");
    }
}

fn names(entries: &[(String, bool)]) -> Vec<String> {
    entries.iter().map(|(name, _)| name.clone()).collect()
}

fn crate_dirs() -> Vec<String> {
    guard::crate_manifests()
        .into_iter()
        .map(|(dir, _)| dir)
        .filter(|dir| !dir.is_empty())
        .collect()
}

#[test]
fn only_the_ffi_crate_opts_out_of_the_workspace_lints() {
    let manifests = guard::crate_manifests();
    let crates = crate_dirs();
    for wanted in [guard::UNSAFE_CRATE, guard::CORE_CRATE, "ci/guard"] {
        assert!(
            crates.iter().any(|dir| dir == wanted),
            "CAUSE: {wanted}/Cargo.toml was not found; the guard names that crate."
        );
    }
    for (dir, manifest) in &manifests {
        pass(guard::check_crate_manifest(dir, manifest, &crates));
        pass(guard::check_no_build_script(
            dir,
            &names(&guard::entries(dir)),
        ));
    }
}

#[test]
fn the_workspace_forbids_unsafe_and_holds_every_crate() {
    pass(guard::check_root_manifest(
        &read("Cargo.toml"),
        &crate_dirs(),
    ));
}

#[test]
fn no_cargo_config_or_second_toolchain_file() {
    pass(guard::check_tree(&guard::tree()));
    pass(guard::check_no_symlinks(&guard::symlinks()));
}

#[test]
fn the_ffi_crate_exports_no_macro() {
    for (file, source) in guard::crate_sources(guard::UNSAFE_CRATE) {
        pass(guard::check_no_exported_macro(&file, &source));
    }
}

#[test]
fn the_core_depends_on_nothing() {
    pass(guard::check_core_manifest(&read(&format!(
        "{}/Cargo.toml",
        guard::CORE_CRATE
    ))));
    pass(guard::check_core_layout(
        &names(&guard::entries(guard::CORE_CRATE)),
        &names(&guard::entries(&format!("{}/src", guard::CORE_CRATE))),
    ));
}

#[test]
fn the_core_does_no_io() {
    pass(guard::check_core_is_no_std(&read(&format!(
        "{}/src/lib.rs",
        guard::CORE_CRATE
    ))));
    let files = guard::crate_sources(guard::CORE_CRATE);
    assert!(
        files.iter().any(|(file, _)| file.ends_with("src/lib.rs")),
        "CAUSE: no source found in crates/core/src."
    );
    for (file, source) in files {
        pass(guard::check_core_source(&file, &source));
    }
}

#[test]
fn no_crate_compiles_a_file_in() {
    let mut read_any = false;
    for dir in crate_dirs() {
        for (file, source) in guard::crate_sources(&dir) {
            read_any = true;
            pass(guard::check_no_file_compiled_in(&file, &source));
        }
    }
    assert!(read_any, "CAUSE: no crate source was found.");
}

#[test]
fn ci_installs_the_pinned_toolchain() {
    let toolchain = read("rust-toolchain.toml");
    pass(guard::check_toolchain_file(&toolchain));
    let workflows = guard::entries(".github/workflows");
    assert!(
        !workflows.is_empty(),
        "CAUSE: .github/workflows holds no workflow."
    );
    for (name, is_dir) in workflows {
        let file = format!(".github/workflows/{name}");
        assert!(
            !is_dir,
            "CAUSE: {file} is a directory; the guard reads workflows only."
        );
        pass(guard::check_workflow(&file, &toolchain, &read(&file)));
    }
    pass(guard::check_ci_runs_the_checks(&read(
        ".github/workflows/ci.yml",
    )));
    for path in guard::tree() {
        if path.ends_with("CMakeLists.txt") || path.ends_with(".cmake") {
            pass(guard::check_build_file(&path, &toolchain, &read(&path)));
        }
    }
    pass(guard::check_mise(&toolchain, &read("mise.toml")));
}

#[test]
fn every_data_snapshot_is_recorded() {
    let sources = guard::entries("data/sources");
    assert!(
        !sources.is_empty(),
        "CAUSE: data/sources holds no snapshot, so no lexicon can be built."
    );
    pass(guard::check_data_layout(
        &names(&guard::entries("data")),
        &sources,
    ));
    pass(guard::check_sources_recorded(
        &names(&sources),
        &read("data/SOURCES.md"),
    ));
}
