//! The proof that each rule bites: a case built to break it, and the refusal it gets.

const INHERITS: &str = "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n";
const OPTS_OUT: &str = "[package]\nname = \"x\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n";

#[test]
fn a_crate_that_drops_the_workspace_lints_is_refused() {
    assert!(guard::check_lints("crates/core", INHERITS).is_ok());
    assert!(guard::check_lints("tools/anything", INHERITS).is_ok());
    for member in ["crates/core", "tools/anything", "ci/guard"] {
        let cause = guard::check_lints(member, OPTS_OUT).unwrap_err();
        assert!(
            cause.starts_with(&format!("CAUSE: {member}/Cargo.toml")),
            "{cause}"
        );
    }
}

#[test]
fn the_ffi_crate_must_keep_its_own_lints() {
    assert!(guard::check_lints("crates/ffi", OPTS_OUT).is_ok());
    let cause = guard::check_lints("crates/ffi", INHERITS).unwrap_err();
    assert!(cause.starts_with("CAUSE: crates/ffi/Cargo.toml"), "{cause}");
}

#[test]
fn a_dependency_in_the_core_is_refused_however_it_is_spelled() {
    let clean =
        "[package]\nname = \"kunchai-core\" # no dependencies here\n\n[lints]\nworkspace = true\n";
    assert!(guard::check_core_has_no_dependencies(clean).is_ok());
    for manifest in [
        "[dependencies]\nserde = \"1\"\n",
        "[dependencies] # a comment after the header\nserde = \"1\"\n",
        "[ dependencies ]\nserde = \"1\"\n",
        "[dependencies.serde]\nversion = \"1\"\n",
        "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
        "[build-dependencies]\ncc = \"1\"\n",
        "[dev-dependencies]\nproptest = \"1\"\n",
        "[package]\nname = \"x\"\ndependencies = { serde = \"1\" }\n",
        "dependencies.serde = \"1\"\n",
        "[\"dependencie\\u0073\"]\nserde = \"1\"\n",
    ] {
        let cause = guard::check_core_has_no_dependencies(manifest).unwrap_err();
        assert!(
            cause.starts_with("CAUSE: crates/core/Cargo.toml:"),
            "{cause}"
        );
    }
}

#[test]
fn allowed_core_source_passes() {
    let source = r#"
        // std::fs is named only in a comment
        /* and std::env in /* a nested */ block comment */
        use std::collections::BTreeMap;
        use std::fmt;
        const NOTE: &str = "std::fs::read is only text here // and so is this";
        const RAW: &str = r"std::net";
        fn first<'a>(words: &'a [&'a str]) -> Option<char> {
            let quote = '"';
            let _ = (quote, '\'', '\n');
            words.first().and_then(|w| w.chars().next())
        }
        fn length(x: f32) -> f32 { x.ln() + std::f32::consts::PI }
    "#;
    if let Err(cause) = guard::check_core_source("crates/core/src/x.rs", source) {
        panic!("{cause}");
    }
}

#[test]
fn file_access_in_the_core_is_refused_however_it_is_spelled() {
    let cause = guard::check_core_source("crates/core/src/x.rs", "fn f() {}\nuse std::fs::read;\n")
        .unwrap_err();
    assert!(
        cause.contains("crates/core/src/x.rs:2") && cause.contains("std::fs"),
        "{cause}"
    );
    for source in [
        "use std::{fs, env};",
        "use std::{collections::BTreeMap, fs};",
        "use std as s;\nfn f() { let _ = s::fs::read(\"x\"); }",
        "use std;",
        "use std::*;",
        "use ::std::fs;",
        "fn f() { let _ = std :: fs :: read(\"x\"); }",
        "fn f() { let _ = std\n    ::env::var(\"HOME\"); }",
        "use std::io::Read;",
        "use std::net::TcpStream;",
        "use std::thread;",
        "use std::process::Command;",
        "use std::time::Instant;",
        "use std::path::Path;",
        "use std::os::fd::RawFd;",
        "use std::sync::mpsc;",
        "fn f() -> &'static str { let s = \"//\"; std::env::var(s).ok(); s }",
        "fn f() { let c = '\"'; std::fs::read(\"x\").ok(); let d = '\"'; }",
        "const L: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");",
        "const S: &str = include_str!(\"x.txt\");",
        "include!(\"generated.rs\");",
        "const H: &str = env!(\"HOME\");",
        "const H: Option<&str> = option_env!(\"HOME\");",
        "fn f() { println!(\"x\"); }",
        "fn f() { eprintln ! (\"x\"); }",
        "fn f() { dbg!(1); }",
        "extern crate std as s;",
        "extern \"C\" { fn getenv(name: *const u8) -> *const u8; }",
        "macro_rules! m { ($root:ident) => { $root::fs::read(\"x\") }; }\nfn f() { let _ = m!(std); }",
    ] {
        let result = guard::check_core_source("crates/core/src/x.rs", source);
        assert!(result.is_err(), "this got through the guard:\n{source}");
    }
}

#[test]
fn blanking_keeps_code_and_line_numbers() {
    let source = "let a = \"x // y\"; // gone\nlet b = r#\"std::fs\"#; /* gone\nstill gone */ let c = 'c';\nfn f<'a>(x: &'a str) {}\n";
    let code = guard::code_only(source);
    assert_eq!(code.lines().count(), source.lines().count());
    assert!(!code.contains("gone") && !code.contains("std::fs") && !code.contains("x // y"));
    for kept in ["let a =", "let b =", "let c =", "fn f<'a>(x: &'a str) {}"] {
        assert!(code.contains(kept), "lost `{kept}` in:\n{code}");
    }
}

#[test]
fn compiling_bytes_in_is_refused_in_any_crate() {
    assert!(
        guard::check_no_bytes_compiled_in(
            "crates/ffi/src/x.rs",
            "// include_bytes!(\"x\") in a comment\nconst S: &str = \"include_bytes!\";\n"
        )
        .is_ok()
    );
    let cause = guard::check_no_bytes_compiled_in(
        "crates/ffi/src/x.rs",
        "\nstatic LEXICON: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");\n",
    )
    .unwrap_err();
    assert!(cause.contains("crates/ffi/src/x.rs:2"), "{cause}");
}

#[test]
fn a_ci_toolchain_that_drifts_is_refused() {
    let toolchain = "[toolchain]\nchannel = \"1.99.0\"\n";
    let good = "      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: \"1.99.0\"\n";
    assert!(guard::check_ci_toolchain(toolchain, good).is_ok());
    assert!(guard::check_ci_toolchain(toolchain, "  toolchain: 1.99.0\n").is_ok());
    let bare = format!("{good}      - run: rustup toolchain install || exit 1\n");
    assert!(guard::check_ci_toolchain(toolchain, &bare).is_ok());
    assert!(
        guard::check_ci_toolchain(
            "[toolchain]\nchannel = '1.99.0'\n",
            "  toolchain: '1.99.0'\n"
        )
        .is_ok()
    );
    for workflow in [
        "with:\n  toolchain: \"1.98.0\"\n".to_string(),
        "# was toolchain: \"1.99.0\"\nwith:\n  toolchain: stable\n".to_string(),
        format!("{good}  other:\n    steps:\n      - with:\n          toolchain: nightly\n"),
        format!("{good}      - uses: dtolnay/rust-toolchain@stable\n"),
        format!("{good}      - run: rustup default nightly\n"),
        format!("{good}      - run: rustup toolchain install nightly\n"),
        format!("{good}      - run: cargo +nightly test\n"),
        "steps:\n  - run: cargo test # toolchain: \"1.99.0\"\n".to_string(),
        "steps:\n  - run: cargo test\n".to_string(),
    ] {
        let result = guard::check_ci_toolchain(toolchain, &workflow);
        assert!(result.is_err(), "this got through the guard:\n{workflow}");
    }
    let cause =
        guard::check_ci_toolchain(toolchain, "with:\n  toolchain: \"1.98.0\"\n").unwrap_err();
    assert!(
        cause.contains("1.99.0") && cause.contains("1.98.0"),
        "{cause}"
    );
    assert!(guard::check_ci_toolchain("[toolchain]\n", "toolchain: \"1.99.0\"").is_err());
}

const TABLE: &str = "| File | Origin | Downloaded | SHA-256 of upstream file | Licence |\n|---|---|---|---|---|\n| `words.tsv` | PyThaiNLP | 2026-12-17 | `abc` | CC0-1.0 |\n| `a.tsv`, `b.tsv` | TNC | 2026-12-17 | `def` | CC0-1.0 |\n";

#[test]
fn an_unrecorded_snapshot_is_refused() {
    let files = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert!(guard::check_sources_recorded(&files(&["words.tsv", "a.tsv", "b.tsv"]), TABLE).is_ok());

    let cause =
        guard::check_sources_recorded(&files(&["words.tsv", "mystery.tsv"]), TABLE).unwrap_err();
    assert!(cause.contains("mystery.tsv"), "{cause}");

    let prose = format!("{TABLE}\nWe do not yet know where `mystery.tsv` came from.\n");
    assert!(guard::check_sources_recorded(&files(&["mystery.tsv"]), &prose).is_err());

    let no_licence = format!("{TABLE}| `new.tsv` | somewhere | 2026-12-17 | `123` | |\n");
    let cause = guard::check_sources_recorded(&files(&["new.tsv"]), &no_licence).unwrap_err();
    assert!(cause.contains("Licence"), "{cause}");

    let short_row = format!("{TABLE}| `new.tsv` | somewhere |\n");
    assert!(guard::check_sources_recorded(&files(&["new.tsv"]), &short_row).is_err());

    let no_table = "`words.tsv` came from PyThaiNLP.";
    assert!(guard::check_sources_recorded(&files(&["words.tsv"]), no_table).is_err());
}
