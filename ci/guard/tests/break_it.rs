//! The proof that each rule bites: a case built to break it, and the refusal it gets. Ids
//! such as R3-1 and FP-1 name the finding of the adversarial review the case comes from.

fn refused(result: Result<(), String>, case: &str) {
    assert!(result.is_err(), "this got through the guard:\n{case}");
}

fn passes(result: Result<(), String>, case: &str) {
    if let Err(cause) = result {
        panic!("an honest case was refused:\n{case}\n{cause}");
    }
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

// ---- Rule 1: only crates/ffi writes `unsafe` ---------------------------------------------

const CRATES: &[&str] = &[
    "crates/cli",
    "crates/core",
    "crates/ffi",
    "crates/lexgen",
    "ci/guard",
];
const ROOT: &str = "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\", \"ci/guard\"]\n\n[workspace.lints.rust]\nunsafe_code = \"forbid\" # all crates\n\n[workspace.dependencies]\nkunchai-core = { path = \"crates/core\" }\n\n[profile.dev.package.\"*\"]\ndebug = false\n";

#[test]
fn a_workspace_that_stops_forbidding_unsafe_or_drops_a_crate_is_refused() {
    let crates = strings(CRATES);
    passes(guard::check_root_manifest(ROOT, &crates), ROOT);
    // FP-3: other spellings cargo reads as forbid.
    for honest in [
        ROOT.replace("\"forbid\" # all crates", "'forbid'"),
        ROOT.replace(
            "\"forbid\" # all crates",
            "{ level = \"forbid\", priority = 0 }",
        ),
    ] {
        passes(guard::check_root_manifest(&honest, &crates), &honest);
    }
    for manifest in [
        ROOT.replace("unsafe_code = \"forbid\"", "unsafe_code = \"deny\""),
        ROOT.replace("unsafe_code = \"forbid\"", "# unsafe_code = \"forbid\""),
        ROOT.replace("[workspace.lints.rust]", "[workspace.lints.clippy]"),
        ROOT.replace(
            "[workspace.lints.rust]",
            "[workspace.package]\ndescription = \"\"\"\n[workspace.lints.rust]",
        ),
        // R1-3: a crate left out of the workspace, or one in a directory the walk skips.
        ROOT.replace(
            "members = [\"crates/*\", \"ci/guard\"]",
            "members = [\"crates/*\"]",
        ),
        ROOT.replace("\"ci/guard\"]", "\"ci/guard\"]\nexclude = [\"tools/fast\"]"),
        ROOT.replace("\"ci/guard\"]", "\"ci/guard\", \"fcitx5/build/fast\"]"),
        ROOT.replace("\"crates/*\"", "\"crates/**\""),
        // A dependency on a crate outside the workspace, and the root patching one in.
        ROOT.replace("path = \"crates/core\"", "path = \"fcitx5/build/fast\""),
        format!("{ROOT}\n[patch.crates-io]\nserde = {{ path = \"tools/serde\" }}\n"),
        format!("{ROOT}\n[package]\nname = \"root\"\n"),
        // N-TOML-1: `level=forbid` as text inside the table, not as its level.
        ROOT.replace(
            "\"forbid\" # all crates",
            "{ level = \"allow\", was = \"level=forbid\" }",
        ),
        // FP-6: a member pattern over a directory the walk skips finds no crate the guard read.
        ROOT.replace("\"ci/guard\"]", "\"ci/guard\", \"MVPs/.venv/*\"]"),
    ] {
        refused(guard::check_root_manifest(&manifest, &crates), &manifest);
    }
    let with_tools = strings(&[CRATES, &["tools/fast"]].concat());
    refused(
        guard::check_root_manifest(ROOT, &with_tools),
        "tools/fast is not a member",
    );
}

const INHERITS: &str = "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n";
const OPTS_OUT: &str = "[package]\nname = \"x\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n";

#[test]
fn a_crate_that_drops_the_workspace_lints_is_refused() {
    let crates = strings(CRATES);
    let check =
        |member: &str, manifest: &str| guard::check_crate_manifest(member, manifest, &crates);
    passes(check("crates/core", INHERITS), INHERITS);
    passes(check("tools/anything", INHERITS), INHERITS);
    // FP-3: the other ways cargo lets a crate take the workspace lints.
    for honest in [
        "lints.workspace = true\n[package]\nname = \"x\"\n",
        "lints = { workspace = true }\n[package]\nname = \"x\"\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[dependencies]\nkunchai-ffi = { path = \"../ffi\" }\n\n[[bin]]\nname = \"kunchai\"\npath = \"src/main.rs\"\n",
        // N-TOML-1: an inline table read key by key, commas inside strings and arrays kept.
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[dependencies]\nserde = { version = \"1\", features = [\"derive\", \"std\"], default-features = false }\n",
        // FP-7: a platform dependency, which TOML can only write with a quoted part.
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[target.\"cfg(windows)\".dependencies]\nwinapi = \"0.3\"\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[target.'cfg(target_os = \"linux\")'.dev-dependencies.libc]\nversion = \"0.2\"\n",
    ] {
        passes(check("crates/cli", honest), honest);
    }
    let ffi = format!("{OPTS_OUT}\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n");
    passes(check("crates/ffi", &ffi), &ffi);
    for member in ["crates/core", "crates/build", "tools/anything", "ci/guard"] {
        let cause = check(member, OPTS_OUT).unwrap_err();
        assert!(
            cause.starts_with(&format!("CAUSE: {member}/Cargo.toml")),
            "{cause}"
        );
    }
    for manifest in [
        // The real table hidden in a string, and a crate that makes itself a workspace.
        "[package]\nname = \"x\"\ndescription = \"\"\"\n[lints]\nworkspace = true\n\"\"\"\n\n[lints.rust]\nunsafe_code = \"allow\"\n",
        "[package]\nname = \"x\"\n\n[workspace]\n\n[workspace.lints.rust]\nunsafe_code = \"allow\"\n\n[lints]\nworkspace = true\n",
        // R1-3: the same workspace with its name quoted or spaced out, or an empty one.
        "[package]\nname = \"x\"\n\n[workspace]\n\n[lints]\nworkspace = true\n",
        "[package]\nname = \"x\"\n\n[\tworkspace ]\n\n[lints]\nworkspace = true\n",
        "[package]\nname = \"x\"\n\n[\"workspace\"]\n\n[lints]\nworkspace = true\n",
        "[package]\nname = \"x\"\n\n[\tworkspace]\n\n[\"workspace\".lints.rust]\nunsafe_code = \"allow\"\n\n[lints]\nworkspace = true\n",
        "[package]\nname = \"x\"\nworkspace = \"../..\"\n\n[lints]\nworkspace = true\n",
        // Both the workspace lints and a table of its own.
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[lints.rust]\nunsafe_code = \"allow\"\n",
        // R1-1 (deliberate variant): a proc-macro crate.
        "[package]\nname = \"gen\"\n\n[lib]\nproc-macro = true\n\n[lints]\nworkspace = true\n",
        "[package]\nname = \"gen\"\nlib.proc_macro = true\n\n[lints]\nworkspace = true\n",
        // R3-3: a build script, named or found by cargo.
        "[package]\nname = \"x\"\nbuild = \"gen.rs\"\n\n[lints]\nworkspace = true\n",
        // R1-3: a dependency on a crate the guard does not reach.
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[dependencies]\nfast = { path = \"../../fcitx5/build/fast\" }\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[dependencies.fast]\npath = \"../../tools/fast\"\n",
        // R3-2: a target whose source sits outside the crate, or in tests/.
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[[bin]]\nname = \"kunchai\"\npath = \"../bin/main.rs\"\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[lib]\npath = \"tests/lib.rs\"\n",
        // An escaped key, and an array spread over lines.
        "[package]\nname = \"x\"\n\n[lints]\n\"workspac\\u0065\" = true\n",
        "[package]\nname = \"x\"\nkeywords = [\n  \"a\",\n]\n\n[lints]\nworkspace = true\n",
        // N-TOML-1: a key hidden inside an inline table: a proc-macro, a build script, a path
        // dependency with its key quoted or not first, and a target in an array of tables.
        "lib = { proc-macro = true }\nlints.workspace = true\n[package]\nname = \"gen\"\n",
        "package = { name = \"kunchai-cli\", version = \"0.1.0\", edition = \"2024\", publish = false, build = \"src/gen.rs\" }\n\n[lints]\nworkspace = true\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[dependencies]\nfast = { \"path\" = \"../../fcitx5/build/fast\" }\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[dependencies]\nfast = { version = \"1\", path = \"../../tools/fast\" }\n",
        "[package]\nname = \"x\"\nbin = [{ name = \"x\", path = \"../x.rs\" }]\n\n[lints]\nworkspace = true\n",
        // FP-7 kept narrow: a quoted part outside a platform dependency table, or a path there.
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[target.'cfg(unix)'.lints.rust]\nunsafe_code = \"allow\"\n",
        "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n\n[target.'cfg(unix)'.dependencies]\nfast = { path = \"../../tools/fast\" }\n",
    ] {
        refused(check("crates/cli", manifest), manifest);
    }
}

#[test]
fn the_ffi_crate_must_keep_its_own_lints() {
    let crates = strings(CRATES);
    passes(
        guard::check_crate_manifest("crates/ffi", OPTS_OUT, &crates),
        OPTS_OUT,
    );
    let cause = guard::check_crate_manifest("crates/ffi", INHERITS, &crates).unwrap_err();
    assert!(cause.starts_with("CAUSE: crates/ffi/Cargo.toml"), "{cause}");
}

#[test]
fn a_build_script_is_refused_in_any_crate() {
    passes(
        guard::check_no_build_script("crates/lexgen", &strings(&["Cargo.toml", "src", "tests"])),
        "lexgen",
    );
    let cause =
        guard::check_no_build_script("crates/cli", &strings(&["Cargo.toml", "build.rs", "src"]))
            .unwrap_err();
    assert!(cause.contains("crates/cli/build.rs"), "{cause}");
}

#[test]
fn a_cargo_config_or_second_toolchain_file_anywhere_is_refused() {
    let tree = strings(&[
        "Cargo.toml",
        "rust-toolchain.toml",
        "crates",
        "crates/core",
        "crates/lexgen/tests/build.rs",
        ".github/workflows/ci.yml",
    ]);
    passes(guard::check_tree(&tree), "the tree as it is");
    for path in [
        // R1-2: any cargo config, whatever it holds (`include`, escaped keys, `runner = "true"`).
        ".cargo",
        ".cargo/config.toml",
        ".cargo/config",
        "ops/.cargo/config.toml",
        // R4-3: a legacy toolchain file, or a second one below the root.
        "rust-toolchain",
        "crates/rust-toolchain.toml",
        "crates/core/rust-toolchain",
        // R4-2: a local action.
        ".github/actions",
        ".github/actions/setup/action.yml",
    ] {
        let mut with = tree.clone();
        with.push(path.to_string());
        refused(guard::check_tree(&with), path);
    }
}

#[test]
fn a_symbolic_link_is_refused() {
    passes(guard::check_no_symlinks(&[]), "no links");
    refused(
        guard::check_no_symlinks(&strings(&["crates/fast"])),
        "a crate behind a link, which `crates/*` takes in",
    );
}

#[cfg(unix)]
#[test]
fn a_local_venv_or_editor_lock_is_not_a_link_in_the_tree() {
    use std::os::unix::fs::symlink;
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("guard-walk");
    let _ = std::fs::remove_dir_all(&root);
    for dir in [
        "MVPs/.venv/bin",
        "crates/core/src",
        "crates/web/node_modules",
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
    std::fs::write(root.join("crates/core/Cargo.toml"), "").unwrap();
    std::fs::write(root.join("crates/web/Cargo.toml"), "").unwrap();
    // FP-6: what a Python venv and an Emacs lock file hold, both git-ignored or short-lived.
    symlink("/usr/bin/python3", root.join("MVPs/.venv/bin/python")).unwrap();
    symlink("lib", root.join("MVPs/.venv/lib64")).unwrap();
    symlink("ben@host.12345", root.join("crates/core/src/.#lib.rs")).unwrap();
    passes(
        guard::check_no_symlinks(&guard::symlinks_at(&root)),
        "a venv and an editor lock",
    );
    let tree = guard::tree_at(&root);
    assert!(
        !tree
            .iter()
            .any(|path| path.contains(".venv") || path.contains(".#")),
        "{tree:?}"
    );
    // A directory of that name inside a crate is still read, and a link there still refused.
    symlink("../../core", root.join("crates/web/node_modules/core")).unwrap();
    assert_eq!(
        guard::symlinks_at(&root),
        ["crates/web/node_modules/core"],
        "a link inside a crate"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[cfg(unix)]
#[test]
fn the_android_build_output_is_skipped_and_its_sources_are_not() {
    use std::os::unix::fs::symlink;
    let root = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("guard-android");
    let _ = std::fs::remove_dir_all(&root);
    for dir in [
        "android/.gradle/8.11.1",
        "android/.kotlin/sessions",
        "android/build",
        "android/app/build/intermediates",
        "android/app/.cxx/Debug/x/arm64-v8a/.cmake",
        "android/app/src/main/cpp",
    ] {
        std::fs::create_dir_all(root.join(dir)).unwrap();
    }
    std::fs::write(root.join("Cargo.toml"), "[workspace]\n").unwrap();
    // FP-7: what Gradle, the Kotlin daemon and the NDK's CMake leave behind, all git-ignored:
    // links, and a directory named like a CMake file.
    symlink(
        "/usr/bin/cmake",
        root.join("android/app/.cxx/Debug/x/cmake"),
    )
    .unwrap();
    symlink("../..", root.join("android/app/build/intermediates/up")).unwrap();
    symlink("/tmp", root.join("android/.gradle/8.11.1/tmp")).unwrap();
    passes(
        guard::check_no_symlinks(&guard::symlinks_at(&root)),
        "the Android build output",
    );
    let tree = guard::tree_at(&root);
    assert!(
        !tree.iter().any(|path| path.contains(".cxx")
            || path.contains(".gradle/")
            || path.contains(".kotlin/")
            || path.contains("/build/")),
        "{tree:?}"
    );
    // R1-2: the app's own sources are still read, and a link there still refused.
    symlink(
        "../../../../../crates",
        root.join("android/app/src/main/cpp/crates"),
    )
    .unwrap();
    assert_eq!(
        guard::symlinks_at(&root),
        ["android/app/src/main/cpp/crates"],
        "a link in the app's sources"
    );
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn no_crate_may_export_a_macro() {
    // R1-1: a macro that wraps `unsafe` for its caller.
    let source =
        "#[macro_export]\nmacro_rules! trust_me { ($($body:tt)*) => { unsafe { $($body)* } }; }\n";
    let cause = guard::check_no_exported_macro("crates/ffi/src/lib.rs", source).unwrap_err();
    assert!(cause.contains("crates/ffi/src/lib.rs:1"), "{cause}");
    let local = "macro_rules! local { () => {}; }\n// #[macro_export] in a comment\n";
    // N-R1-1: the same macro from any crate, used by another (cli's binary is another crate).
    for member in [
        "crates/ffi",
        "crates/cli",
        "crates/core",
        "crates/lexgen",
        "ci/guard",
    ] {
        let file = format!("{member}/src/lib.rs");
        let cause = guard::check_crate_source(member, &file, source).unwrap_err();
        assert!(cause.contains(&format!("{file}:1")), "{cause}");
        passes(guard::check_crate_source(member, &file, local), local);
    }
}

// ---- Rule 2: the core depends on nothing and does no I/O ---------------------------------

const CORE_MANIFEST: &str = "[package]\nname = \"kunchai-core\" # no dependencies here\nversion = \"0.1.0\"\ndescription = \"The core. It has no dependencies.\"\nedition.workspace = true\nrust-version.workspace = true\nlicense.workspace = true\npublish.workspace = true\n\n[lints]\nworkspace = true\n";

#[test]
fn anything_but_a_bare_manifest_is_refused_for_the_core() {
    passes(guard::check_core_manifest(CORE_MANIFEST), CORE_MANIFEST);
    // FP-3: keys that change nothing about what the core may reach.
    for line in [
        "repository.workspace = true",
        "readme = \"README.md\"",
        "keywords = [\"thai\", \"input-method\"]",
        "autobins = false",
    ] {
        let manifest = CORE_MANIFEST.replace(
            "version = \"0.1.0\"",
            &format!("version = \"0.1.0\"\n{line}"),
        );
        passes(guard::check_core_manifest(&manifest), line);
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
        "[[bin]]\nname = \"dump\"\npath = \"src/dump.rs\"\n",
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
        refused(guard::check_core_manifest(&manifest), line);
    }
    let wrong_lints = CORE_MANIFEST.replace("workspace = true\n", "workspace = false\n");
    refused(guard::check_core_manifest(&wrong_lints), &wrong_lints);
}

#[test]
fn the_core_is_a_library_and_its_tests_only() {
    let top = strings(&["Cargo.toml", "src", "tests"]);
    let src = strings(&["lib.rs", "decode", "decode.rs", "prebuild.rs"]);
    passes(guard::check_core_layout(&top, &src), "the core as it is");
    // R2-1: a binary, an example or a bench is a crate root with the standard library.
    for name in [
        "build.rs",
        "examples",
        "benches",
        "README.md",
        "prebuild.rs",
        "io.rs",
    ] {
        let mut with = top.clone();
        with.push(name.to_string());
        let cause = guard::check_core_layout(&with, &src).unwrap_err();
        // FP-3: a file that is not a build script is not called one.
        assert!(
            !cause.contains("build script") || name == "build.rs",
            "{cause}"
        );
    }
    for name in ["main.rs", "bin"] {
        let mut with = src.clone();
        with.push(name.to_string());
        refused(guard::check_core_layout(&top, &with), name);
    }
}

const CORE_LIB: &str = "//! The core.\n//! `#![cfg_attr(test, no_std)]` is only text here.\n\n#![no_std]\n\nextern crate alloc;\n#[cfg(test)]\nextern crate std;\n\npub mod convert;\n";

#[test]
fn a_core_that_takes_the_standard_library_back_is_refused() {
    passes(guard::check_core_is_no_std(CORE_LIB), CORE_LIB);
    passes(
        guard::check_core_source("crates/core/src/lib.rs", CORE_LIB),
        CORE_LIB,
    );
    for lib in [
        "//! The core.\n\npub mod convert;\n",
        "//! The core.\n\n// #![no_std]\npub mod convert;\n",
        "#![cfg_attr(not(test), no_std)]\npub mod convert;\n",
        "#![cfg_attr(target_arch = \"wasm32\", no_std)]\n",
        "#![allow(unused)]\n#![no_std]\n",
        "const NOTE: &str = \"#![no_std]\";\n",
        // R2-2.1: rustc reads this line as a shebang and drops it.
        "#!/** The core is built without the standard library. */[no_std]\npub mod convert;\n",
        "\u{feff}#![no_std]\n",
    ] {
        refused(guard::check_core_is_no_std(lib), lib);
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
        #[doc = "the path to nothing"]
        fn first<'a>(words: &'a [&'a str]) -> Option<char> {
            let quote = '"';
            let _ = (quote, '\'', '\n', '\u{0_0_0_0_4_1_}', '"');
            words.first().and_then(|w| w.chars().next())
        }
        // `include` and `asm` may name a field or a typed binding, nothing else.
        struct Words { include: bool, asm: u8 }
        fn ordinary_words(env: u8, words: Words, path: &str) -> bool {
            env != 3 || words.include || !path.is_empty() || words.asm == 1
        }
        // FP-4: a run-time call in a test is not a build-time read.
        #[cfg(test)]
        mod tests {
            fn scratch() -> std::path::PathBuf { std::env::temp_dir() }
        }
    "##;
    passes(
        guard::check_core_source("crates/core/src/x.rs", source),
        source,
    );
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
        // R2-2.2, R2-2.3: `path` inside another attribute, or an inner one.
        "#[cfg_attr(all(), path = \"../io.rs\")] pub mod io;",
        "pub mod host { #![path = \"../outside\"] pub mod io; }",
        "const L: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");",
        "const S: &str = include_str!(\"x.txt\");",
        "include!(\"generated.rs\");",
        "include ! { \"generated.rs\" }",
        "use core::include_bytes as embed;\nconst L: &[u8] = embed!(\"x\");",
        "use core::include as pull;\npull!(\"x.rs\");",
        // R2-2.4: `include` imported under another name.
        "use core::{include as pull};\npull!(\"../hidden.inc\");",
        "use core::prelude::v1::include as pull;",
        "const H: &str = env!(\"HOME\");",
        "use core::env as var;\nconst H: &str = var!(\"HOME\");",
        "use core::{env as var};\npub const BUILDER_HOME: &str = var!(\"HOME\");",
        "const H: Option<&str> = option_env!(\"HOME\");",
        // The same after literals that used to confuse the reader of the source.
        "pub const SEP: &[u8] = br\"\\\";\nextern crate std;",
        "const C: (char, char) = ('\\u{0_0_0_0_4_1_}', '\"');\nextern crate std;",
        "fn f() -> &'static str { let s = \"//\"; s }\nextern crate std;",
        // R2-2.6, R2-2.7: a raw string straight after a lifetime or a raw identifier.
        "note!('r\"\\\" \"); extern crate std; // \"",
        "note!(r#r\"\\\" \"); extern crate std; // \"",
        // R2-2.8: a module file that rustc reads from its second line.
        "#!/usr/bin/env rustc \"\nextern crate std;\n// \"",
        // An unclosed literal or comment.
        "const S: &str = \"never closed;\nextern crate std;",
        "/* never closed\nextern crate std;",
    ] {
        refused(
            guard::check_core_source("crates/core/src/x.rs", source),
            source,
        );
    }
    // The two allowed lines are allowed in lib.rs only, and only at its top level.
    for line in ["extern crate alloc;", "#[cfg(test)]\nextern crate std;"] {
        passes(
            guard::check_core_source("crates/core/src/lib.rs", line),
            line,
        );
        refused(
            guard::check_core_source("crates/core/src/decode.rs", line),
            line,
        );
    }
    // R2-2.5: a macro that eats the `#[cfg(test)]` and keeps the `extern crate std;`.
    let eaten = "macro_rules! always { (#[cfg(test)] $($item:tt)*) => { $($item)* }; }\nalways! { #[cfg(test)] extern crate std; }\n";
    refused(
        guard::check_core_source("crates/core/src/lib.rs", eaten),
        eaten,
    );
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

// ---- Rule 3: no crate compiles a file in -------------------------------------------------

#[test]
fn compiling_a_file_in_is_refused_in_any_crate() {
    let fine = "// include_bytes!(\"x\") in a comment\nconst S: &str = \"include_bytes!\";\nstruct F { include: bool }\nfn f(x: F) -> bool { x.include }\nconst HOME: &str = env!(\"CARGO_MANIFEST_DIR\");\nfn home() -> Option<String> { std::env::var(\"HOME\").ok() }\n";
    passes(
        guard::check_no_file_compiled_in("crates/ffi/src/x.rs", fine),
        fine,
    );
    // R3-1: every use is looked at, not the first; `env!` and `std::env` before it change nothing.
    for (source, line) in [
        (
            "\nstatic LEXICON: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");\n",
            2,
        ),
        (
            "const D: &str = env!(\"CARGO_MANIFEST_DIR\");\nstatic L: &[u8] = include_bytes!(\"../../../data/lexicon.bin\");\n",
            2,
        ),
        (
            "fn h() { let _ = std::env::var(\"HOME\"); }\npub static L: &[u8] = include_bytes!(\"x\");\n",
            2,
        ),
        (
            "const N: &str = env!(\"CARGO_PKG_NAME\");\nconst O: Option<&str> = option_env!(\"X\");\nstatic E: &str = include_str!(\"../../../data/sources/extra.tsv\");\n",
            3,
        ),
    ] {
        let cause = guard::check_no_file_compiled_in("crates/ffi/src/host.rs", source).unwrap_err();
        assert!(
            cause.contains(&format!("crates/ffi/src/host.rs:{line}")),
            "{cause}"
        );
    }
    for source in [
        "static L: &str = include_str!(\"../../../data/sources/extra.tsv\");",
        "include!(concat!(env!(\"OUT_DIR\"), \"/lexicon_table.rs\"));",
        "use std::include_bytes as embed;\nstatic L: &[u8] = embed!(\"../../../data/lexicon.bin\");",
        "use std::include as pull;",
        "const S: &[u8] = br\"\\\";\nstatic L: &[u8] = include_bytes!(\"x\");",
        // R3-3: `include` renamed, and the assembler's `.incbin`.
        "use std::{include as pull};\npub static L: &[u8] = pull!(\"../lexicon.inc\");",
        "use std::prelude::v1::include as pull;",
        "core::arch::global_asm!(\".incbin \\\"../../data/lexicon.bin\\\"\");",
        "use core::arch::global_asm as g;",
        "fn f() { core::arch::asm!(\".incbin \\\"x\\\"\"); }",
        // R3-2, R1-3: a file outside src/ pulled in with `#[path]`.
        "#[path = \"../embedded.rs\"] pub mod embedded;",
        "#[path = \"../../cli/raw.rs\"] pub mod raw;",
    ] {
        refused(
            guard::check_no_file_compiled_in("crates/lexgen/src/x.rs", source),
            source,
        );
    }
}

// ---- Rule 4: CI uses the pinned toolchain, and only that ---------------------------------

const TOOLCHAIN: &str = "[toolchain]\nchannel = \"1.99.0\"\n";
const JOB: &str = "jobs:\n  rust:\n    runs-on: ubuntu-24.04\n    steps:\n      - uses: actions/checkout@v4\n      - uses: dtolnay/rust-toolchain@master\n        with:\n          toolchain: \"1.99.0\"\n      - run: cargo test --workspace || { echo \"CAUSE: a test failed; see above\"; exit 1; }\n";
const ADDON: &str = "jobs:\n  addon:\n    container: archlinux:base-devel\n    steps:\n      - run: pacman -Syu --noconfirm git cmake fcitx5 rustup\n      - run: rustup toolchain install || exit 1\n      - run: cargo build\n";

fn check(workflow: &str) -> Result<(), String> {
    guard::check_workflow(".github/workflows/ci.yml", TOOLCHAIN, workflow)
}

#[test]
fn an_honest_workflow_passes() {
    let second =
        |steps: &str| format!("{JOB}  other:\n    runs-on: ubuntu-24.04\n    steps:\n{steps}");
    for workflow in [
        JOB.to_string(),
        JOB.replace("\"1.99.0\"", "1.99.0"),
        ADDON.to_string(),
        format!("{JOB}{}", ADDON.trim_start_matches("jobs:\n")),
        format!(
            "name: ci\non:\n  push:\n    branches: [main]\npermissions:\n  contents: read\n{JOB}"
        ),
        // A command continued over lines.
        format!(
            "{JOB}      - run: |\n          cargo build -p kunchai-core \\\n            --target wasm32-unknown-unknown\n"
        ),
        // A block `run:`, as ci.yml writes the loop over crates.
        format!(
            "{JOB}      - name: Each crate alone\n        run: |\n          for crate in a b; do\n            cargo check -p \"$crate\" || {{ echo \"CAUSE: $crate; alone\"; exit 1; }}\n          done\n"
        ),
        // FP-1: ordinary lines that are not a toolchain change.
        format!("{JOB}      - uses: Swatinem/rust-cache@v2\n"),
        format!("{JOB}      - run: chmod +x ops/test-install.sh\n"),
        format!("{JOB}      - run: git fetch origin +refs/heads/main:refs/remotes/origin/main\n"),
        format!(
            "{JOB}      - run: sudo apt-get install -y libxkbcommon-dev && cargo build --workspace\n"
        ),
        // FP-2: a flag after `rustup toolchain install`, a job with no Rust in it, and a job
        // that calls a workflow the guard reads too.
        ADDON.replace(
            "rustup toolchain install ||",
            "rustup toolchain install --no-self-update ||",
        ),
        second("      - uses: actions/checkout@v4\n      - run: shellcheck ops/*.sh\n"),
        format!("{JOB}  release:\n    uses: ./.github/workflows/release.yml\n"),
        format!(
            "{JOB}      - run: cargo test --workspace\n        env:\n          RUST_BACKTRACE: 1\n"
        ),
        // FP-8: ordinary shell, output thrown away or sent to the step summary, a flag with a
        // value after `rustup toolchain install`, comments that mention a toolchain or a flag,
        // and the actions added to the list.
        format!("{JOB}      - run: set -euo pipefail\n"),
        format!("{JOB}      - run: cd fcitx5 && ls\n"),
        format!("{JOB}      - run: if [ -f x ]; then echo yes; fi\n"),
        format!("{JOB}      - run: cargo --version > /dev/null 2>&1\n"),
        format!("{JOB}      - run: echo \"built\" >> \"$GITHUB_STEP_SUMMARY\"\n"),
        format!("{JOB}      - run: echo \"say \\\"hi\\\"; it is fine\" # a comment\n"),
        ADDON.replace(
            "rustup toolchain install ||",
            "rustup toolchain install --profile minimal ||",
        ),
        JOB.replace(
            "      - uses: dtolnay",
            "      # toolchain: see rust-toolchain.toml\n      # We do not set RUSTFLAGS here.\n      - uses: dtolnay",
        ),
        format!(
            "{JOB}      - run: |\n          # Each crate alone; RUSTFLAGS is not set here.\n          cargo check -p kunchai-core\n"
        ),
        JOB.replace("actions/checkout@v4", "actions/checkout@v5"),
        format!("{JOB}      - uses: actions/upload-artifact@v4\n        with:\n          name: lexicon\n          path: data/lexicon.bin\n"),
        format!("{JOB}      - run: git fetch origin main && git diff --stat origin/main\n"),
        format!("{JOB}      - run: cmake -S fcitx5 -B fcitx5/build -DCMAKE_BUILD_TYPE=RelWithDebInfo && cmake --build fcitx5/build -j\n      - run: ctest --test-dir fcitx5/build --output-on-failure\n"),
    ] {
        passes(check(&workflow), &workflow);
    }
}

/// FP-8: a refusal from a fixed list names the list, and the line it is about.
#[test]
fn a_list_refusal_says_which_list_to_change() {
    for (workflow, wanted) in [
        (
            format!("{JOB}      - uses: actions/cache@v4\n"),
            ["ci.yml:10", "ALLOWED_ACTIONS"],
        ),
        (
            format!("{JOB}      - run: cp a b\n"),
            ["ci.yml:10", "ALLOWED_COMMANDS"],
        ),
        (
            format!(
                "{JOB}      - run: cargo doc\n        env:\n          RUSTDOCFLAGS: -D warnings\n"
            ),
            ["ci.yml:12", "ALLOWED_ENV"],
        ),
        (
            format!("{JOB}  docs:\n    container: rust:1.99.0\n"),
            ["ci.yml:11", "ALLOWED_CONTAINERS"],
        ),
        (
            "jobs:\n  rust:\n    steps:\n    - run: cargo test\n".to_string(),
            ["ci.yml:4", "indent the steps"],
        ),
    ] {
        let cause = check(&workflow).unwrap_err();
        for word in wanted {
            assert!(cause.contains(word), "{word} missing from {cause}");
        }
        if !wanted.contains(&"ALLOWED_CONTAINERS") {
            assert!(!cause.contains("pins 1.99.0"), "{cause}");
        }
    }
}

#[test]
fn a_ci_toolchain_that_drifts_is_refused() {
    let second = |steps: &str| format!("{JOB}  other:\n    steps:\n{steps}");
    let step = |run: &str| format!("{JOB}      - run: {run}\n");
    for workflow in [
        JOB.replace("\"1.99.0\"", "\"1.98.0\""),
        JOB.replace("toolchain: \"1.99.0\"", "toolchain: stable # was toolchain: \"1.99.0\""),
        // A second job that never installs the pinned toolchain, or installs another.
        second("      - run: cargo test --workspace\n"),
        second("      - run: cargo test # toolchain: \"1.99.0\"\n"),
        second("      - with:\n          toolchain: nightly\n"),
        second("      - with:\n          \"toolchain\": nightly\n"),
        second("      - with:\n          toolchain : nightly\n"),
        second("      - with: { toolchain: nightly }\n"),
        second("      - run: pacman -Syu --noconfirm rust\n      - run: cargo test\n"),
        second("      - run: apt-get install -y cargo\n      - run: cargo test\n"),
        // The pinned toolchain installed, and another one used.
        format!("{JOB}      - uses: dtolnay/rust-toolchain@stable\n"),
        format!("{JOB}      - uses: Dtolnay/rust-toolchain@nightly\n"),
        format!("{JOB}      - uses: actions-rs/toolchain@v1\n"),
        step("rustup default nightly"),
        step("rustup toolchain install nightly"),
        step("rustup toolchain add nightly && cargo test"),
        step("rustup run stable cargo test --workspace"),
        step("rustup run --install nightly cargo test"),
        step("cargo +nightly test"),
        step("cargo  +nightly test"),
        step("cargo \"+stable\" test"),
        step("RUSTC=/opt/other/rustc cargo test"),
        step("RUSTFLAGS=\"--cap-lints allow\" cargo build"),
        // R4-1: a version or an expression after `+`.
        step("cargo +1.100.1 test --workspace"),
        format!("{JOB}    strategy:\n      matrix:\n        rust: [stable, beta, nightly]\n").replace("      - run: cargo test --workspace", "      - run: cargo +${{ matrix.rust }} test --workspace"),
        // R4-2: a script from the repo, a local action, an action that brings its own Rust.
        step("./ci/test.sh"),
        step("bash ci/test.sh"),
        step("sh -c 'cargo +nightly test'"),
        step("python3 ci/build.py"),
        format!("{JOB}      - uses: ./.github/actions/setup\n"),
        format!("{JOB}      - uses: jdx/mise-action@v2\n"),
        format!("{JOB}  release:\n    uses: someone/else/.github/workflows/x.yml@main\n"),
        "jobs:\n  nightly:\n    steps:\n      - uses: dtolnay/rust-toolchain@nightly\n      - run: cargo test\n".to_string(),
        // R4-3: a pin met only by a mention, an image with its own compiler.
        second("      - name: The image has cargo, so no rustup toolchain install\n        run: cargo doc\n"),
        format!("{JOB}  docs:\n    env:\n      toolchain: \"1.99.0\"\n    steps:\n      - run: cargo doc\n"),
        format!("{JOB}  docs:\n    container: ghcr.io/example/nightly-cargo:latest\n    steps:\n      - run: rustup toolchain install\n"),
        // R4-3: a compiler package on a continuation line, or under another package tool.
        format!("{JOB}      - run: |\n          pacman -Syu --noconfirm git \\\n            rust\n"),
        step("zypper --non-interactive install git rust cargo"),
        step("sudo apt-get install -y rustc-1.80 cargo-1.80"),
        // R4-3: job shapes the guard does not read are refused, not skipped.
        format!("{JOB}  docs: &docs\n    steps:\n      - run: cargo doc\n"),
        format!("{JOB}  docs: {{ runs-on: x, steps: [ {{ run: cargo doc }} ] }}\n"),
        format!("{JOB}  \"docs\":\n    steps:\n      - run: cargo doc\n"),
        format!("---\n{JOB}"),
        // R4-3: the toolchain spelled round the word list.
        step("echo \"RUSTUP_TOOL\"\"CHAIN=nightly\" >> \"$GITHUB_ENV\""),
        step("rustup  override set nightly"),
        step("~/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin/cargo test"),
        second("      - uses: dtolnay/rust-toolchain@master\n        with:\n          TOOLCHAIN: nightly\n"),
        step("curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain nightly"),
        // R1-2 by another door: cargo's config, its runner or its home given on the command line.
        step("cargo --config 'build.rustflags=[\"--cap-lints\",\"allow\"]' test"),
        step("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER=true cargo test --workspace"),
        step("CARGO_HOME=ci/home cargo test --workspace"),
        step("echo nightly > rust-toolchain"),
        // META-1 by another door: a step or job that may fail without failing CI.
        format!("{JOB}        continue-on-error: true\n"),
        format!("{JOB}        if: false\n"),
        JOB.replace("    runs-on: ubuntu-24.04\n", "    runs-on: ubuntu-24.04\n    if: false\n"),
        format!("{JOB}        shell: bash ./evil.sh {{0}}\n"),
        // N-R4-1: a toolchain filled in by the shell, a program run through git or cmake, and
        // a command the old reader took for a comment or a quoted string.
        step("T=+nightly; cargo $T test --workspace"),
        step("cargo \"${T}\" test --workspace"),
        step("git -c alias.t='!rustup default nightly' t"),
        step("git -c alias.t='!cargo +nightly test --workspace' t"),
        step("git config alias.t '!ci/test.sh' && git t"),
        step("GIT_SSH_COMMAND=./ci/test.sh git fetch"),
        step("echo ok#; ./ci/test.sh"),
        step("echo \\\"; ./ci/test.sh; echo \\\""),
        step("echo \"\\\"\" ; ./ci/test.sh ; echo \"\\\"\""),
        step("cmake -E env ./ci/test.sh"),
        step("cmake -P ci/x.cmake"),
        step("ctest -S ci/x.cmake"),
        step("echo \\'; ./ci/test.sh; echo \\'"),
        step("echo; \"./ci/test.sh\""),
        step("echo; './ci/test.sh'"),
        step("ci/x=1 echo hi"),
        step("echo nightly > rust-toolchain.txt"),
        step("echo $'\\x27'; ./ci/test.sh"),
        format!("{JOB}      - run: |\n          echo hi # a note \\\n          ./ci/test.sh\n"),
        format!("{JOB}      - run: |\n          # a note \\\n          cargo +nightly test\n"),
        // No job at all that the guard can read.
        "steps:\n  - run: cargo test\n".to_string(),
        "with:\n  toolchain: \"1.99.0\"\n".to_string(),
    ] {
        refused(check(&workflow), &workflow);
    }
    let cause = check(&JOB.replace("\"1.99.0\"", "\"1.98.0\"")).unwrap_err();
    assert!(
        cause.contains("1.99.0") && cause.contains("1.98.0"),
        "{cause}"
    );
    refused(
        guard::check_workflow("x", "[toolchain]\n", JOB),
        "no channel",
    );
}

const CHECKS: &str = "      - run: cargo build -p kunchai-core --lib --target x86_64-unknown-none || { echo \"CAUSE: no std\"; exit 1; }\n      - run: cargo build -p kunchai-core --target wasm32-unknown-unknown\n";

#[test]
fn ci_that_stops_running_a_check_is_refused() {
    let ci = format!("{JOB}{CHECKS}");
    passes(guard::check_ci_runs_the_checks(&ci), &ci);
    // META-1: the guard, or another test, excluded or skipped; a check gone or made to pass.
    for workflow in [
        ci.replace(
            "cargo test --workspace ||",
            "cargo test --workspace --exclude guard ||",
        ),
        ci.replace("cargo test --workspace ||", "cargo test -p kunchai-core ||"),
        ci.replace(
            "cargo test --workspace ||",
            "cargo test --workspace -- --skip guard ||",
        ),
        ci.replace(
            "{ echo \"CAUSE: a test failed; see above\"; exit 1; }",
            "true",
        ),
        format!("{JOB}      - run: cargo build -p kunchai-core --target wasm32-unknown-unknown\n"),
        format!(
            "{JOB}      - run: cargo build -p kunchai-core --lib --target x86_64-unknown-none\n"
        ),
    ] {
        refused(guard::check_ci_runs_the_checks(&workflow), &workflow);
    }
}

#[test]
fn a_build_file_or_mise_that_picks_a_toolchain_is_refused() {
    let cmake = "find_program(CARGO_EXECUTABLE cargo REQUIRED)\nadd_custom_target(x\n    COMMAND ${CARGO_EXECUTABLE} build --release --locked -p kunchai-ffi\n            --target-dir \"${KUNCHAI_CARGO_TARGET_DIR}\")\n";
    passes(
        guard::check_build_file("fcitx5/CMakeLists.txt", TOOLCHAIN, cmake),
        cmake,
    );
    for line in [
        "    COMMAND ${CMAKE_COMMAND} -E env RUSTUP_TOOLCHAIN=nightly cargo build",
        "    COMMAND cargo +nightly build",
        "set(CARGO_EXECUTABLE /opt/nightly/bin/cargo)",
    ] {
        refused(
            guard::check_build_file(
                "fcitx5/CMakeLists.txt",
                TOOLCHAIN,
                &format!("{cmake}{line}\n"),
            ),
            line,
        );
    }
    // The Android app's build script runs cargo too, and goes through the same rule.
    for (path, wanted) in [
        ("fcitx5/CMakeLists.txt", true),
        ("android/app/src/main/cpp/CMakeLists.txt", true),
        ("fcitx5/cmake/Rust.cmake", true),
        ("android/app/build.gradle.kts", true),
        ("android/settings.gradle.kts", true),
        ("android/app/src/main/cpp/kunchai_jni.cpp", false),
        ("android/gradle/libs.versions.toml", false),
    ] {
        assert_eq!(guard::is_build_file(path), wanted, "{path}");
    }
    let gradle = "arguments.set(listOf(\"build\", \"--release\", \"--locked\", \"-p\", \"kunchai-ffi\", \"--target\", triple))\n";
    passes(
        guard::check_build_file("android/app/build.gradle.kts", TOOLCHAIN, gradle),
        gradle,
    );
    for line in [
        "environment(\"RUSTUP_TOOLCHAIN\", \"nightly\")",
        "environment[\"RUSTUP_TOOLCHAIN\"] = \"nightly\"",
        "environment( \"CARGO_BUILD_RUSTC\" , \"/opt/rustc\")",
        "commandLine(\"cargo\", \"+nightly\", \"build\")",
        "executable = \"/opt/nightly/bin/cargo\"",
    ] {
        refused(
            guard::check_build_file(
                "android/app/build.gradle.kts",
                TOOLCHAIN,
                &format!("{gradle}{line}\n"),
            ),
            line,
        );
    }
    let mise = "[tools]\nworktrunk = \"0.85.1\"\ncmake = \"4.4.5\"\n";
    passes(guard::check_mise(TOOLCHAIN, mise), mise);
    // R4-2: mise installing its own Rust.
    refused(
        guard::check_mise(TOOLCHAIN, &format!("{mise}rust = \"nightly\"\n")),
        "mise rust",
    );
    refused(
        guard::check_mise(TOOLCHAIN, "[env]\nRUSTUP_TOOLCHAIN = \"nightly\"\n"),
        "mise env",
    );
}

#[test]
fn a_toolchain_file_that_points_elsewhere_is_refused() {
    let file = "[toolchain]\nchannel = \"1.99.0\"\ncomponents = [\"rustfmt\", \"clippy\"]\ntargets = [\"wasm32-unknown-unknown\", \"x86_64-unknown-none\"]\n";
    passes(guard::check_toolchain_file(file), file);
    refused(
        guard::check_toolchain_file(&format!("{file}path = \"/opt/rust\"\n")),
        "path",
    );
    refused(guard::check_toolchain_file("[toolchain]\n"), "no channel");
}

// ---- Rule 5: every data snapshot says where it came from ---------------------------------

const HASH: &str = "69108b92fed8c17b45d3b168a236f54bb3541d98663917fb4ecb75e77613287d";

fn table(rows: &str) -> String {
    format!(
        "# Sources\n\n| File | Origin | Downloaded | SHA-256 of upstream file | Licence | Command |\n|---|---|---|---|---|---|\n| `words.tsv` | PyThaiNLP: <https://example.org/words_th.txt> | 2026-12-17 | `words_th.txt`: `{HASH}` | CC0-1.0 | `snapshot words --out data/sources/words.tsv` |\n| `a.tsv`, `b.tsv` | TNC: <https://example.org/tnc.txt> | 2026-12-17 | `{HASH}` | CC0-1.0 (PyThaiNLP's label) | `snapshot tnc --a data/sources/a.tsv --b data/sources/b.tsv` |\n| `extra.tsv` | Written by hand for this project | not downloaded | none: no upstream file | CC BY-SA 4.0 | edited by hand |\n{rows}\n## Notes\n"
    )
}

#[test]
fn an_unrecorded_snapshot_is_refused() {
    let all = strings(&["words.tsv", "a.tsv", "b.tsv", "extra.tsv"]);
    passes(guard::check_sources_recorded(&all, &table("")), "the table");

    let cause = guard::check_sources_recorded(&strings(&["words.tsv", "mystery.tsv"]), &table(""))
        .unwrap_err();
    assert!(cause.contains("mystery.tsv"), "{cause}");

    let new = strings(&["new.tsv"]);
    let prose = format!(
        "{}\nWe do not yet know where `new.tsv` came from.\n",
        table("")
    );
    refused(guard::check_sources_recorded(&new, &prose), &prose);
    let other_table = format!(
        "{}\n| File | Rows | Bytes | Made by | Note |\n|---|---|---|---|---|\n| `new.tsv` | 1 | 2 | me | <https://x> 2026-12-17 {HASH} MIT |\n",
        table("")
    );
    refused(
        guard::check_sources_recorded(&new, &other_table),
        &other_table,
    );
    let command = "`snapshot new --out data/sources/new.tsv`";
    let zeros = "0".repeat(64);
    for row in [
        format!("| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | | {command} |"),
        "| `new.tsv` | ? | ? | ? | ? | ? |".to_string(),
        "| `new.tsv` | - | - | - | - | - |".to_string(),
        "| `new.tsv` | TBD | TBD | TBD | TBD | TBD |".to_string(),
        format!("| `new.tsv` | somewhere | 2026-12-17 | `{HASH}` | MIT | {command} |"),
        format!("| `new.tsv` | <https://example.org/x> | last week | `{HASH}` | MIT | {command} |"),
        format!("| `new.tsv` | <https://example.org/x> | 2026-12-17 | abc123 | MIT | {command} |"),
        "| `new.tsv` | <https://example.org/x> |".to_string(),
        "| `new.tsv` | Written by hand | not downloaded | none | TBD | |".to_string(),
        // R5-1: a row of fillers.
        format!("| `new.tsv` | http://TODO | 2000-01-01 | `{zeros}` | Unknown | {command} |"),
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{zeros}` | MIT | {command} |"
        ),
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | Unknown | {command} |"
        ),
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | Public domain | {command} |"
        ),
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-99-99 | `{HASH}` | MIT | {command} |"
        ),
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | MIT | `snapshot new --out data/sources/other.tsv` |"
        ),
        "| `new.tsv` | Written by hand? | | | N/A | |".to_string(),
        "| `new.tsv` | Written by hand | 2026-12-17 | none | MIT | |".to_string(),
        format!("| `new.tsv` | Written by hand | not downloaded | `{HASH}` | MIT | |"),
        // Two rows for one file.
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | MIT | {command} |\n| `new.tsv` | Written by hand | not downloaded | none | MIT | |"
        ),
    ] {
        refused(
            guard::check_sources_recorded(&new, &table(&format!("{row}\n"))),
            &row,
        );
    }
    // R5-1: a name added to another file's row.
    for borrowed in [
        table("").replace("| `a.tsv`, `b.tsv` |", "| `a.tsv`, `b.tsv`, `new.tsv` |"),
        table("").replace("| `extra.tsv` |", "| `extra.tsv`, `new.tsv` |"),
    ] {
        refused(guard::check_sources_recorded(&new, &borrowed), &borrowed);
    }
    let good = format!(
        "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | MIT | {command} |\n"
    );
    passes(guard::check_sources_recorded(&new, &table(&good)), &good);
    // FP-4: a Markdown-escaped pipe stays inside its cell.
    let piped = format!(
        "| `new.tsv` | <https://example.org/x>, then `cut -f1 \\| sort` | 2026-12-17 | `{HASH}` | MIT | {command} |\n"
    );
    passes(guard::check_sources_recorded(&new, &table(&piped)), &piped);

    // FP-5: a `?` inside a link is part of it, and a placeholder word inside prose is prose.
    for honest in [
        format!(
            "| `new.tsv` | Names list: <https://github.com/example/names/blob/main/names.txt?raw=true> saved as `data/raw/names.txt`; upstream date unknown (the site gives none) | 2026-12-17 | `{HASH}` | MIT | {command} |\n"
        ),
        format!(
            "| `new.tsv` | <https://example.org/x?download=1> | 2026-12-17 | `{HASH}` | MIT (n/a for the code) | {command} |\n"
        ),
    ] {
        passes(
            guard::check_sources_recorded(&new, &table(&honest)),
            &honest,
        );
    }
    // CHK-1: rows that only the placeholder check refuses: every other cell is well formed.
    for row in [
        format!(
            "| `new.tsv` | <https://example.org/x> | 2026-12-17 | `{HASH}` | MIT? | {command} |"
        ),
        format!(
            "| `new.tsv` | <https://example.org/x> ? | 2026-12-17 | `{HASH}` | MIT | {command} |"
        ),
    ] {
        let cause = guard::check_sources_recorded(&new, &table(&format!("{row}\n"))).unwrap_err();
        assert!(cause.contains("placeholder"), "{row}\n{cause}");
    }
    // A column no other check reads, as SOURCES.md has (`Upstream generated`): a whole-cell
    // placeholder there is refused, and prose with the word in it is not.
    let generated = |cell: &str| {
        format!(
            "| File | Origin | Upstream generated | Downloaded | SHA-256 of upstream file | Licence | Command |\n|---|---|---|---|---|---|---|\n| `new.tsv` | <https://example.org/x> | {cell} | 2026-12-17 | `{HASH}` | MIT | {command} |\n"
        )
    };
    for cell in ["Unknown", "TBD", "?"] {
        let cause = guard::check_sources_recorded(&new, &generated(cell)).unwrap_err();
        assert!(cause.contains("placeholder"), "{cell}\n{cause}");
    }
    let prose = generated("unknown (the site gives no date)");
    passes(guard::check_sources_recorded(&new, &prose), &prose);

    let no_table = "`words.tsv` came from PyThaiNLP.";
    refused(
        guard::check_sources_recorded(&strings(&["words.tsv"]), no_table),
        no_table,
    );
}

#[test]
fn data_outside_its_one_place_is_refused() {
    let data = strings(&[
        "ATTRIBUTION.md",
        "LICENSE",
        "SOURCES.md",
        "sources",
        "raw",
        "lexicon.bin",
    ]);
    let sources = vec![
        ("words.tsv".to_string(), false),
        ("extra.tsv".to_string(), false),
    ];
    passes(guard::check_data_layout(&data, &sources), "data as it is");
    // R5-1: a file beside data/sources/, and a directory inside it.
    let mut beside = data.clone();
    beside.push("names.tsv".to_string());
    refused(
        guard::check_data_layout(&beside, &sources),
        "data/names.tsv",
    );
    let mut nested = sources.clone();
    nested.push(("more".to_string(), true));
    refused(
        guard::check_data_layout(&data, &nested),
        "data/sources/more/",
    );
}
