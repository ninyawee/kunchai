//! The proof that each rule bites: a case built to break it, and the refusal it gets.

const INHERITS: &str = "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n";
const OPTS_OUT: &str = "[package]\nname = \"x\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n";

#[test]
fn a_workspace_that_stops_forbidding_unsafe_is_refused() {
    let forbids = "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\" # all crates\n";
    assert!(guard::check_workspace_forbids_unsafe(forbids).is_ok());
    for manifest in [
        "[workspace]\nmembers = [\"crates/*\"]\n",
        "[workspace.lints.rust]\nunsafe_code = \"deny\"\n",
        "[workspace.lints.rust]\n# unsafe_code = \"forbid\"\n",
        "[workspace.lints.clippy]\nunsafe_code = \"forbid\"\n",
        "[workspace.package]\ndescription = \"\"\"\n[workspace.lints.rust]\nunsafe_code = \"forbid\"\n\"\"\"\n",
    ] {
        let result = guard::check_workspace_forbids_unsafe(manifest);
        assert!(result.is_err(), "this got through the guard:\n{manifest}");
    }
}

#[test]
fn a_crate_that_drops_the_workspace_lints_is_refused() {
    assert!(guard::check_lints("crates/core", INHERITS).is_ok());
    assert!(guard::check_lints("tools/anything", INHERITS).is_ok());
    for member in ["crates/core", "crates/build", "tools/anything", "ci/guard"] {
        let cause = guard::check_lints(member, OPTS_OUT).unwrap_err();
        assert!(
            cause.starts_with(&format!("CAUSE: {member}/Cargo.toml")),
            "{cause}"
        );
    }
    // The real table hidden in a string, and a crate that makes itself a workspace.
    let hidden = "[package]\nname = \"x\"\ndescription = \"\"\"\n[lints]\nworkspace = true\n\"\"\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n";
    assert!(guard::check_lints("crates/lexgen", hidden).is_err());
    let own = "[package]\nname = \"x\"\n\n[workspace]\n\n[workspace.lints.rust]\nunsafe_code = \"allow\"\n\n[lints]\nworkspace = true\n";
    assert!(guard::check_lints("tools/x", own).is_err());
}

#[test]
fn the_ffi_crate_must_keep_its_own_lints() {
    assert!(guard::check_lints("crates/ffi", OPTS_OUT).is_ok());
    let cause = guard::check_lints("crates/ffi", INHERITS).unwrap_err();
    assert!(cause.starts_with("CAUSE: crates/ffi/Cargo.toml"), "{cause}");
}

#[test]
fn a_cargo_config_that_changes_the_compiler_is_refused() {
    assert!(guard::check_cargo_config(".cargo/config.toml", "[alias]\nt = \"test\"\n").is_ok());
    for config in [
        "[build]\nrustflags = [\"--cap-lints\", \"allow\"]\n",
        "[target.x86_64-unknown-linux-gnu]\nrustflags = [\"-A\", \"unsafe_code\"]\n",
        "[build]\nrustc-wrapper = \"/opt/other\"\n",
        "[env]\nRUSTFLAGS = \"--cap-lints allow\"\n",
        "[lints.rust]\nunsafe_code = \"allow\"\n",
    ] {
        let result = guard::check_cargo_config(".cargo/config.toml", config);
        assert!(result.is_err(), "this got through the guard:\n{config}");
    }
}

const CORE_MANIFEST: &str = "[package]\nname = \"kunchai-core\" # no dependencies here\nversion = \"0.1.0\"\ndescription = \"The core. It has no dependencies.\"\nedition.workspace = true\nrust-version.workspace = true\nlicense.workspace = true\npublish.workspace = true\n\n[lints]\nworkspace = true\n";

#[test]
fn anything_but_a_bare_manifest_is_refused_for_the_core() {
    if let Err(cause) = guard::check_core_manifest(CORE_MANIFEST) {
        panic!("{cause}");
    }
    for extra in [
        "[dependencies]\nserde = \"1\"\n",
        "[dependencies] # a comment after the header\nserde = \"1\"\n",
        "[ dependencies ]\nserde = \"1\"\n",
        "[dependencies.serde]\nversion = \"1\"\n",
        "[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n",
        "[build-dependencies]\ncc = \"1\"\n",
        "[dev-dependencies]\nproptest = \"1\"\n",
        "[\"dependencie\\u0073\"]\nserde = \"1\"\n",
        "[lib]\npath = \"../ffi/src/host.rs\"\n",
        "[features]\nstd = []\n",
        "[lints.rust]\nunsafe_code = \"allow\"\n",
    ] {
        let manifest = format!("{CORE_MANIFEST}\n{extra}");
        let cause = guard::check_core_manifest(&manifest).unwrap_err();
        assert!(
            cause.starts_with("CAUSE: crates/core/Cargo.toml:"),
            "{cause}"
        );
    }
    for line in [
        "dependencies = { serde = \"1\" }",
        "dependencies.serde = \"1\"",
        "build = \"build.rs\"",
        "links = \"z\"",
        "description = \"\"\"",
        "name = { workspace = true }",
    ] {
        let manifest = CORE_MANIFEST.replace("version = \"0.1.0\"", line);
        let result = guard::check_core_manifest(&manifest);
        assert!(result.is_err(), "this got through the guard:\n{line}");
    }
    let wrong_lints = CORE_MANIFEST.replace("workspace = true\n", "workspace = false\n");
    assert!(guard::check_core_manifest(&wrong_lints).is_err());
}

#[test]
fn a_build_script_in_the_core_is_refused() {
    let files = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert!(guard::check_core_files(&files(&["Cargo.toml", "src/lib.rs"])).is_ok());
    let cause = guard::check_core_files(&files(&["Cargo.toml", "build.rs"])).unwrap_err();
    assert!(cause.contains("crates/core/build.rs"), "{cause}");
}

const CORE_LIB: &str = "//! The core.\n//! `#![cfg_attr(test, no_std)]` is only text here.\n\n#![no_std]\n\nextern crate alloc;\n#[cfg(test)]\nextern crate std;\n\npub mod convert;\n";

#[test]
fn a_core_that_takes_the_standard_library_back_is_refused() {
    assert!(guard::check_core_is_no_std(CORE_LIB).is_ok());
    assert!(guard::check_core_source("crates/core/src/lib.rs", CORE_LIB).is_ok());
    for lib in [
        "//! The core.\n\npub mod convert;\n",
        "//! The core.\n\n// #![no_std]\npub mod convert;\n",
        "#![cfg_attr(not(test), no_std)]\npub mod convert;\n",
        "#![cfg_attr(target_arch = \"wasm32\", no_std)]\n",
        "#![allow(unused)]\n#![no_std]\n",
        "const NOTE: &str = \"#![no_std]\";\n",
    ] {
        let result = guard::check_core_is_no_std(lib);
        assert!(result.is_err(), "this got through the guard:\n{lib}");
    }
}

#[test]
fn ordinary_core_source_passes() {
    let source = r##"
        // extern crate std; is named only in a comment
        /* and include_bytes! in /* a nested */ block comment */
        use alloc::collections::BTreeMap;
        use core::fmt;
        const NOTE: &str = "extern crate std; include_str!(\"x\") // only text";
        const RAW: &str = r#"include_bytes!("lexicon.bin")"#;
        const SEP: &[u8] = br"\";
        const BYTES: &[u8] = b"extern \" crate";
        fn first<'a>(words: &'a [&'a str]) -> Option<char> {
            let quote = '"';
            let _ = (quote, '\'', '\n', '\u{0_0_0_0_4_1_}', '"');
            words.first().and_then(|w| w.chars().next())
        }
        fn ordinary_words(env: u8, include: bool, path: &str) -> bool {
            env != 3 || include != false || !path.is_empty()
        }
    "##;
    if let Err(cause) = guard::check_core_source("crates/core/src/x.rs", source) {
        panic!("{cause}");
    }
}

#[test]
fn every_way_out_of_the_core_is_refused() {
    let cause = guard::check_core_source("crates/core/src/x.rs", "fn f() {}\nextern crate std;\n")
        .unwrap_err();
    assert!(
        cause.contains("crates/core/src/x.rs:2") && cause.contains("extern"),
        "{cause}"
    );
    for source in [
        // The standard library, taken back under any condition or name.
        "extern crate std;",
        "extern crate std as s;",
        "#[cfg(not(target_arch = \"wasm32\"))]\nextern crate std;",
        "#[cfg(feature = \"std\")] extern crate std;",
        "extern crate alloc as std;",
        // C functions.
        "extern \"C\" { fn getenv(name: *const u8) -> *const u8; }",
        "unsafe extern \"C\" { fn open(path: *const u8, flags: i32) -> i32; }",
        "pub extern \"C\" fn exported() {}",
        // A file from outside the crate, or read in at build time.
        "#[path = \"../../ffi/src/host.rs\"]\nmod host;",
        "# [ path = \"x.rs\" ] mod x;",
        "const L: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");",
        "const S: &str = include_str!(\"x.txt\");",
        "include!(\"generated.rs\");",
        "include ! { \"generated.rs\" }",
        "use core::include_bytes as embed;\nconst L: &[u8] = embed!(\"x\");",
        "use core::include as pull;\npull!(\"x.rs\");",
        "const H: &str = env!(\"HOME\");",
        "use core::env as var;\nconst H: &str = var!(\"HOME\");",
        "const H: Option<&str> = option_env!(\"HOME\");",
        // The same after literals that used to confuse the reader of the source.
        "pub const SEP: &[u8] = br\"\\\";\nextern crate std;",
        "const C: (char, char) = ('\\u{0_0_0_0_4_1_}', '\"');\nextern crate std;",
        "fn f() -> &'static str { let s = \"//\"; s }\nextern crate std;",
    ] {
        let result = guard::check_core_source("crates/core/src/x.rs", source);
        assert!(result.is_err(), "this got through the guard:\n{source}");
    }
    // The two allowed lines are allowed in lib.rs only.
    for line in ["extern crate alloc;", "#[cfg(test)]\nextern crate std;"] {
        assert!(guard::check_core_source("crates/core/src/lib.rs", line).is_ok());
        assert!(guard::check_core_source("crates/core/src/decode.rs", line).is_err());
    }
}

#[test]
fn blanking_keeps_code_and_line_numbers() {
    let source = "let a = \"x // y\"; // gone\nlet b = r#\"std::fs\"#; /* gone\nstill gone */ let c = 'c';\nfn f<'a>(x: &'a str) {}\nlet d = br\"\\\"; let e = 1;\n";
    let code = guard::code_only(source);
    assert_eq!(code.lines().count(), source.lines().count());
    assert!(!code.contains("gone") && !code.contains("std::fs") && !code.contains("x // y"));
    for kept in [
        "let a =",
        "let b =",
        "let c =",
        "fn f<'a>(x: &'a str) {}",
        "let e = 1;",
    ] {
        assert!(code.contains(kept), "lost `{kept}` in:\n{code}");
    }
}

#[test]
fn compiling_a_file_in_is_refused_in_any_crate() {
    let fine = "// include_bytes!(\"x\") in a comment\nconst S: &str = \"include_bytes!\";\nfn f(include: bool) -> bool { include }\nconst HOME: &str = env!(\"CARGO_MANIFEST_DIR\");\n";
    assert!(guard::check_no_file_compiled_in("crates/ffi/src/x.rs", fine).is_ok());
    let cause = guard::check_no_file_compiled_in(
        "crates/ffi/src/x.rs",
        "\nstatic LEXICON: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");\n",
    )
    .unwrap_err();
    assert!(cause.contains("crates/ffi/src/x.rs:2"), "{cause}");
    for source in [
        "static L: &str = include_str!(\"../../../data/sources/extra.tsv\");",
        "include!(concat!(env!(\"OUT_DIR\"), \"/lexicon_table.rs\"));",
        "use std::include_bytes as embed;\nstatic L: &[u8] = embed!(\"../../../data/lexicon.bin\");",
        "use std::include as pull;",
        "const S: &[u8] = br\"\\\";\nstatic L: &[u8] = include_bytes!(\"x\");",
    ] {
        let result = guard::check_no_file_compiled_in("crates/lexgen/src/x.rs", source);
        assert!(result.is_err(), "this got through the guard:\n{source}");
    }
}

const TOOLCHAIN: &str = "[toolchain]\nchannel = \"1.99.0\"\n";
const JOB: &str = "jobs:\n  rust:\n    steps:\n      - uses: actions/checkout@v4\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: \"1.99.0\"\n      - run: cargo test --workspace || { echo \"CAUSE: a test failed\"; exit 1; }\n";

#[test]
fn a_ci_toolchain_that_drifts_is_refused() {
    assert!(guard::check_ci_toolchain(TOOLCHAIN, JOB).is_ok());
    let unquoted = JOB.replace("\"1.99.0\"", "1.99.0");
    assert!(guard::check_ci_toolchain(TOOLCHAIN, &unquoted).is_ok());
    let single = JOB.replace("\"1.99.0\"", "'1.99.0'");
    assert!(guard::check_ci_toolchain("[toolchain]\nchannel = '1.99.0'\n", &single).is_ok());
    let bare = "jobs:\n  addon:\n    container: archlinux:base-devel\n    steps:\n      - run: pacman -Syu --noconfirm git cmake fcitx5 rustup\n      - run: rustup toolchain install || exit 1\n      - run: cargo build\n";
    assert!(guard::check_ci_toolchain(TOOLCHAIN, bare).is_ok());
    let two_jobs = format!("{JOB}{}", bare.trim_start_matches("jobs:\n"));
    assert!(guard::check_ci_toolchain(TOOLCHAIN, &two_jobs).is_ok());

    let second_job = |steps: &str| format!("{JOB}  other:\n    steps:\n{steps}");
    for workflow in [
        JOB.replace("\"1.99.0\"", "\"1.98.0\""),
        JOB.replace(
            "toolchain: \"1.99.0\"",
            "toolchain: stable # was toolchain: \"1.99.0\"",
        ),
        // A second job that never installs the pinned toolchain, or installs another.
        second_job("      - run: cargo test --workspace\n"),
        second_job("      - run: cargo test # toolchain: \"1.99.0\"\n"),
        second_job("      - with:\n          toolchain: nightly\n"),
        second_job("      - with:\n          \"toolchain\": nightly\n"),
        second_job("      - with:\n          toolchain : nightly\n"),
        second_job("      - with: { toolchain: nightly }\n"),
        second_job("      - run: pacman -Syu --noconfirm rust\n      - run: cargo test\n"),
        second_job("      - run: apt-get install -y cargo\n      - run: cargo test\n"),
        // The pinned toolchain installed, and another one used.
        format!("{JOB}      - uses: dtolnay/rust-toolchain@stable\n"),
        format!("{JOB}      - uses: Dtolnay/rust-toolchain@nightly\n"),
        format!("{JOB}      - uses: actions-rs/toolchain@v1\n"),
        format!("{JOB}      - run: rustup default nightly\n"),
        format!("{JOB}      - run: rustup toolchain install nightly\n"),
        format!("{JOB}      - run: rustup toolchain add nightly && cargo test\n"),
        format!("{JOB}      - run: rustup run stable cargo test --workspace\n"),
        format!("{JOB}      - run: rustup run --install nightly cargo test\n"),
        format!("{JOB}      - run: cargo +nightly test\n"),
        format!("{JOB}      - run: cargo  +nightly test\n"),
        format!("{JOB}      - run: cargo \"+stable\" test\n"),
        format!("{JOB}      - run: RUSTC=/opt/other/rustc cargo test\n"),
        format!("{JOB}      - run: RUSTFLAGS=\"--cap-lints allow\" cargo build\n"),
        // No job at all that the guard can read.
        "steps:\n  - run: cargo test\n".to_string(),
        "with:\n  toolchain: \"1.99.0\"\n".to_string(),
    ] {
        let result = guard::check_ci_toolchain(TOOLCHAIN, &workflow);
        assert!(result.is_err(), "this got through the guard:\n{workflow}");
    }
    let cause =
        guard::check_ci_toolchain(TOOLCHAIN, &JOB.replace("\"1.99.0\"", "\"1.98.0\"")).unwrap_err();
    assert!(
        cause.contains("1.99.0") && cause.contains("1.98.0"),
        "{cause}"
    );
    assert!(guard::check_ci_toolchain("[toolchain]\n", JOB).is_err());
}

const HASH: &str = "69108b92fed8c17b45d3b168a236f54bb3541d98663917fb4ecb75e77613287d";

fn table(rows: &str) -> String {
    format!(
        "# Sources\n\n| File | Origin | Downloaded | SHA-256 of upstream file | Licence |\n|---|---|---|---|---|\n| `words.tsv` | PyThaiNLP: <https://example.org/words_th.txt> | 2026-12-17 | `words_th.txt`: `{HASH}` | CC0-1.0 |\n| `a.tsv`, `b.tsv` | TNC: <https://example.org/tnc.txt> | 2026-12-17 | `{HASH}` | CC0-1.0 |\n| `extra.tsv` | Written by hand for this project | not downloaded | none: no upstream file | CC BY-SA 4.0 |\n{rows}\n## Notes\n"
    )
}

#[test]
fn an_unrecorded_snapshot_is_refused() {
    let files = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let all = files(&["words.tsv", "a.tsv", "b.tsv", "extra.tsv"]);
    if let Err(cause) = guard::check_sources_recorded(&all, &table("")) {
        panic!("{cause}");
    }

    let cause = guard::check_sources_recorded(&files(&["words.tsv", "mystery.tsv"]), &table(""))
        .unwrap_err();
    assert!(cause.contains("mystery.tsv"), "{cause}");

    let new = files(&["new.tsv"]);
    let prose = format!(
        "{}\nWe do not yet know where `new.tsv` came from.\n",
        table("")
    );
    assert!(guard::check_sources_recorded(&new, &prose).is_err());
    let other_table = format!(
        "{}\n| File | Rows | Bytes | Made by | Note |\n|---|---|---|---|---|\n| `new.tsv` | 1 | 2 | me | <https://x> 2026-12-17 {HASH} MIT |\n",
        table("")
    );
    assert!(guard::check_sources_recorded(&new, &other_table).is_err());
    for row in [
        format!("| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | |"),
        "| `new.tsv` | ? | ? | ? | ? |".to_string(),
        "| `new.tsv` | - | - | - | - |".to_string(),
        "| `new.tsv` | TBD | TBD | TBD | TBD |".to_string(),
        format!("| `new.tsv` | somewhere | 2026-12-17 | `{HASH}` | MIT |"),
        format!("| `new.tsv` | <https://example.org/x> | last week | `{HASH}` | MIT |"),
        "| `new.tsv` | <https://example.org/x> | 2026-12-17 | abc123 | MIT |".to_string(),
        "| `new.tsv` | <https://example.org/x> |".to_string(),
        "| `new.tsv` | Written by hand | not downloaded | none | TBD |".to_string(),
    ] {
        let result = guard::check_sources_recorded(&new, &table(&format!("{row}\n")));
        assert!(result.is_err(), "this got through the guard:\n{row}");
    }
    let good = format!("| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | MIT |\n");
    assert!(guard::check_sources_recorded(&new, &table(&good)).is_ok());

    let no_table = "`words.tsv` came from PyThaiNLP.";
    assert!(guard::check_sources_recorded(&files(&["words.tsv"]), no_table).is_err());
}
