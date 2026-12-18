//! `include/kunchai.h` is written by hand; these tests fail when it and `src/lib.rs` disagree.

use std::collections::BTreeSet;

const HEADER: &str = include_str!("../include/kunchai.h");
const SOURCE: &str = include_str!("../src/lib.rs");

/// The `kunchai_*` names followed by `(` in `text`.
fn functions(text: &str, after: &str) -> BTreeSet<String> {
    text.lines()
        .filter_map(|line| {
            let at = line.find(after)? + after.len();
            let rest = &line[at..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            (name.starts_with("kunchai_") && rest[name.len()..].starts_with('(')).then_some(name)
        })
        .collect()
}

#[test]
fn every_header_function_is_exported_and_every_export_is_declared() {
    let declared: BTreeSet<String> = HEADER
        .lines()
        .filter(|line| !line.trim_start().starts_with("/*") && !line.trim_start().starts_with('*'))
        .flat_map(|line| {
            line.match_indices("kunchai_")
                .filter_map(|(at, _)| {
                    let rest = &line[at..];
                    let name: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    rest[name.len()..].starts_with('(').then_some(name)
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let exported = functions(SOURCE, "extern \"C\" fn ");
    assert!(exported.len() >= 25, "found only {exported:?}");
    assert_eq!(declared, exported);
}

#[test]
fn key_codes_match() {
    for (name, value) in kunchai_ffi::KEY_CODES {
        let line = format!("#define {name} {value}");
        assert!(
            HEADER
                .lines()
                .any(|l| l == line || l.starts_with(&format!("{line} "))),
            "kunchai.h lacks `{line}`"
        );
    }
    let defined = HEADER
        .lines()
        .filter(|l| l.starts_with("#define KUNCHAI_KEY_"))
        .count();
    assert_eq!(defined, kunchai_ffi::KEY_CODES.len());
}

#[test]
fn page_size_matches_the_session() {
    let line = format!(
        "#define KUNCHAI_PAGE_SIZE {}\n",
        kunchai_core::session::PAGE_SIZE
    );
    assert!(HEADER.contains(&line), "kunchai.h lacks `{}`", line.trim());
}

#[test]
fn abi_version_matches() {
    let line = format!(
        "#define KUNCHAI_ABI_VERSION {}u",
        kunchai_ffi::KUNCHAI_ABI_VERSION
    );
    assert!(HEADER.contains(&line), "kunchai.h lacks `{line}`");
    assert_eq!(
        kunchai_ffi::kunchai_abi_version(),
        kunchai_ffi::KUNCHAI_ABI_VERSION
    );
}
