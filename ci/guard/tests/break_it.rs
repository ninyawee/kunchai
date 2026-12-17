//! The proof that each rule bites: a case built to break it, and the refusal it gets.

const INHERITS: &str = "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n";
const OPTS_OUT: &str = "[package]\nname = \"x\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n";

#[test]
fn a_crate_that_drops_the_workspace_lints_is_refused() {
    assert!(guard::check_lints("core", INHERITS).is_ok());
    let cause = guard::check_lints("core", OPTS_OUT).unwrap_err();
    assert!(
        cause.starts_with("CAUSE: crates/core/Cargo.toml"),
        "{cause}"
    );
}

#[test]
fn the_ffi_crate_must_keep_its_own_lints() {
    assert!(guard::check_lints("ffi", OPTS_OUT).is_ok());
    let cause = guard::check_lints("ffi", INHERITS).unwrap_err();
    assert!(cause.starts_with("CAUSE: crates/ffi/Cargo.toml"), "{cause}");
}

#[test]
fn a_dependency_in_the_core_is_refused() {
    assert!(
        guard::check_core_has_no_dependencies(
            "[package]\nname = \"kunchai-core\"\n\n[dependencies]\n"
        )
        .is_ok()
    );
    let cause = guard::check_core_has_no_dependencies(
        "[dependencies]\n# a comment is fine\nserde = \"1\"\n",
    )
    .unwrap_err();
    assert!(cause.contains("serde"), "{cause}");
}

#[test]
fn file_access_in_the_core_is_refused() {
    assert!(
        guard::check_core_source(
            "crates/core/src/x.rs",
            "// std::fs is named only in a comment\nfn f() {}\n"
        )
        .is_ok()
    );
    let cause = guard::check_core_source("crates/core/src/x.rs", "fn f() {}\nuse std::fs::read;\n")
        .unwrap_err();
    assert!(
        cause.contains("crates/core/src/x.rs:2") && cause.contains("std::fs"),
        "{cause}"
    );
    for forbidden in guard::HOST_ONLY {
        assert!(
            guard::check_core_source("x.rs", &format!("use {forbidden}::Thing;")).is_err(),
            "{forbidden} got through"
        );
    }
}

#[test]
fn a_ci_toolchain_that_drifts_is_refused() {
    let toolchain = "[toolchain]\nchannel = \"1.99.0\"\n";
    assert!(guard::check_ci_toolchain(toolchain, "with:\n  toolchain: \"1.99.0\"\n").is_ok());
    let cause =
        guard::check_ci_toolchain(toolchain, "with:\n  toolchain: \"1.98.0\"\n").unwrap_err();
    assert!(cause.contains("1.99.0"), "{cause}");
    assert!(guard::check_ci_toolchain("[toolchain]\n", "toolchain: \"1.99.0\"").is_err());
}

#[test]
fn an_unrecorded_snapshot_is_refused() {
    let files = vec!["words.tsv".to_string(), "mystery.tsv".to_string()];
    assert!(
        guard::check_sources_recorded(&files[..1], "| `words.tsv` | PyThaiNLP | CC0-1.0 |").is_ok()
    );
    let cause =
        guard::check_sources_recorded(&files, "| `words.tsv` | PyThaiNLP | CC0-1.0 |").unwrap_err();
    assert!(cause.contains("mystery.tsv"), "{cause}");
}
