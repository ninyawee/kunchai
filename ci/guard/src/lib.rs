//! The repo's rules as functions over file text, so each can be run on the real tree
//! (`tests/workspace.rs`) and on a case built to break it (`tests/break_it.rs`).
//!
//! A refusal is a `CAUSE:` line that names what broke and where the rule is written.
//!
//! The order of preference, strongest first:
//!
//! 1. The compiler. `crates/core` is `#![no_std]` and CI builds it for `x86_64-unknown-none`,
//!    a target that has no standard library at all, so no trick of spelling brings `std` back
//!    into the core's library. `unsafe_code = "forbid"` is the compiler's too.
//! 2. Allow-lists that fail closed: what the core directory holds, which actions, containers,
//!    commands and options a workflow may use, which manifest keys may hold a path, which
//!    crates the workspace has. Anything not on a list is refused, however it is spelled, and
//!    the refusal names the list (ops owns them).
//! 3. Text rules, only where neither of the above reaches, and then on the words that follow
//!    a tool's name rather than on the whole line.
//!
//! None of this stops a deliberate, obfuscated attempt; that is what review is for.

use std::fs;
use std::path::{Path, PathBuf};

/// The one crate allowed to write `unsafe`, because a C ABI cannot be written without it.
pub const UNSAFE_CRATE: &str = "crates/ffi";

/// The core crate, which depends on nothing and does no I/O.
pub const CORE_CRATE: &str = "crates/core";

/// The repository root, found from this crate's manifest directory.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

// ---- TOML, read one line at a time and refused when it is not that simple ----------------

/// A TOML line without its `#` comment. A `#` inside a quoted string is kept.
fn without_toml_comment(line: &str) -> &str {
    let mut quote = None;
    for (at, c) in line.char_indices() {
        match (quote, c) {
            (None, '#') => return &line[..at],
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            _ => {}
        }
    }
    line
}

/// One `key = value` line of a TOML file, with the table it sits in.
#[derive(Debug)]
struct TomlEntry {
    line: usize,
    /// The table and key joined with dots, all whitespace removed: `lints.rust.unsafe_code`.
    key: String,
    value: String,
    /// A `[table]` header, recorded on its own so an empty table is seen too.
    header: bool,
}

/// Every `key = value` line of a manifest, or the first line the guard cannot read as one.
/// Multi-line strings and arrays, backslash escapes, and quoted keys are refused, so a key is
/// always spelled the way cargo reads it. `quoted_tables` names the tables that may have a
/// quoted part in their header (the root's `[profile.dev.package."*"]`).
fn toml_entries(
    file: &str,
    text: &str,
    quoted_tables: &dyn Fn(&str) -> bool,
) -> Result<Vec<TomlEntry>, String> {
    let refuse = |number: usize, line: &str, why: &str| {
        Err(format!(
            "CAUSE: {file}:{} {why} (`{}`). The guard reads manifests one plain line at a time; write it that way (REPO.md, Rules).",
            number + 1,
            line.trim()
        ))
    };
    let mut table = String::new();
    let mut entries = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let code = without_toml_comment(line).trim();
        if code.is_empty() {
            continue;
        }
        if code.contains("\"\"\"") || code.contains("'''") || code.contains('\\') {
            return refuse(
                number,
                code,
                "has a multi-line string or a backslash, which can hide a line or spell a key another way",
            );
        }
        if code.starts_with('[') {
            let header: String = code.chars().filter(|c| !c.is_whitespace()).collect();
            let inner = header
                .strip_prefix("[[")
                .and_then(|rest| rest.strip_suffix("]]"))
                .or_else(|| {
                    header
                        .strip_prefix('[')
                        .and_then(|rest| rest.strip_suffix(']'))
                });
            let Some(inner) = inner else {
                return refuse(number, code, "is a table header the guard cannot read");
            };
            if inner.contains(['"', '\'']) && !quoted_tables(inner) {
                return refuse(number, code, "quotes a table name");
            }
            table = inner.to_string();
            entries.push(TomlEntry {
                line: number + 1,
                key: table.clone(),
                value: String::new(),
                header: true,
            });
            continue;
        }
        let Some((key, value)) = code.split_once('=') else {
            return refuse(
                number,
                code,
                "is not `key = value` on one line (a value spread over lines is not read)",
            );
        };
        let key: String = key.chars().filter(|c| !c.is_whitespace()).collect();
        if key.is_empty() || key.contains(['"', '\'']) {
            return refuse(number, code, "quotes a key");
        }
        let value = value.trim();
        let opens = value.matches(['[', '{']).count();
        let closes = value.matches([']', '}']).count();
        if opens != closes {
            return refuse(
                number,
                code,
                "opens an array or table it does not close on the same line",
            );
        }
        let key = if table.is_empty() {
            key
        } else {
            format!("{table}.{key}")
        };
        if let Err(why) = push_value(&mut entries, number + 1, key, value) {
            return refuse(number, code, why);
        }
    }
    Ok(entries)
}

/// Records `key = value`. An inline table is recorded as the table it is: a header for `key`
/// and one entry per key inside it, so `lib = { proc-macro = true }` is `lib.proc-macro` to
/// every rule, as it is to cargo.
fn push_value(
    entries: &mut Vec<TomlEntry>,
    line: usize,
    key: String,
    value: &str,
) -> Result<(), &'static str> {
    if value.starts_with('[') && value.contains('{') {
        return Err("has a table inside an array");
    }
    let Some(inner) = value.strip_prefix('{') else {
        entries.push(TomlEntry {
            line,
            key,
            value: value.to_string(),
            header: false,
        });
        return Ok(());
    };
    let inner = inner
        .strip_suffix('}')
        .ok_or("has an inline table that does not end the value")?;
    entries.push(TomlEntry {
        line,
        key: key.clone(),
        value: String::new(),
        header: true,
    });
    for part in split_top_level(inner)? {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (inner_key, inner_value) = part
            .split_once('=')
            .ok_or("has an inline table with a part that is not `key = value`")?;
        let inner_key: String = inner_key.chars().filter(|c| !c.is_whitespace()).collect();
        let bare = !inner_key.is_empty()
            && inner_key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'));
        if !bare {
            return Err("quotes a key inside an inline table");
        }
        push_value(
            entries,
            line,
            format!("{key}.{inner_key}"),
            inner_value.trim(),
        )?;
    }
    Ok(())
}

/// The parts of an inline table's inside, split at the commas that are not inside a string,
/// an array or a nested table.
fn split_top_level(inner: &str) -> Result<Vec<&str>, &'static str> {
    let mut parts = Vec::new();
    let mut quote = None;
    let mut depth = 0i32;
    let mut start = 0;
    for (at, c) in inner.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '[' | '{') => depth += 1,
            (None, ']' | '}') => depth -= 1,
            (None, ',') if depth == 0 => {
                parts.push(&inner[start..at]);
                start = at + 1;
            }
            _ => {}
        }
        if depth < 0 {
            return Err("closes a table or array it did not open");
        }
    }
    if quote.is_some() || depth != 0 {
        return Err("has an inline table the guard cannot read");
    }
    parts.push(&inner[start..]);
    Ok(parts)
}

fn unquoted(value: &str) -> &str {
    let value = value.trim();
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner;
        }
    }
    value
}

/// A value with its whitespace and quotes removed, for comparing simple values.
fn squeezed(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '"' | '\''))
        .collect()
}

/// `dir` joined with a relative `path`, `.` and `..` resolved; `None` if it leaves the root.
fn joined(dir: &str, path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// What a `path` key sets, judged by the table it sits in. `dir` is the manifest's directory
/// relative to the root and `crates` every crate directory in the tree.
fn path_offence(dir: &str, context: &str, path: &str, crates: &[String]) -> Option<String> {
    let segments: Vec<&str> = context.split('.').collect();
    if segments
        .iter()
        .any(|segment| segment.ends_with("dependencies"))
    {
        let target = joined(dir, path);
        return match target {
            Some(target) if crates.contains(&target) => None,
            _ => Some(format!(
                "depends on `{path}`, which is not one of the workspace's crates, so no rule of the guard reaches it"
            )),
        };
    }
    match segments.as_slice() {
        [target @ ("lib" | "bin" | "test" | "example" | "bench")] => {
            let leaves = path.starts_with('/') || path.split('/').any(|part| part == "..");
            let in_tests = path.starts_with("tests/");
            if leaves || (in_tests && *target != "test") {
                Some(format!(
                    "points a `{target}` target at `{path}`; a target's source stays inside its crate, and only a test may live in tests/"
                ))
            } else {
                None
            }
        }
        _ => Some(format!(
            "sets a `path` under `{context}`, which the guard does not know"
        )),
    }
}

/// Every `path` a manifest sets, each judged by `path_offence`.
fn check_paths(
    file: &str,
    dir: &str,
    entries: &[TomlEntry],
    crates: &[String],
) -> Result<(), String> {
    for entry in entries.iter().filter(|entry| !entry.header) {
        let Some(context) = entry.key.strip_suffix(".path") else {
            continue;
        };
        if let Some(offence) = path_offence(dir, context, unquoted(&entry.value), crates) {
            return Err(format!(
                "CAUSE: {file}:{} {offence} (REPO.md, Rules).",
                entry.line
            ));
        }
    }
    Ok(())
}

// ---- Rule 1: only crates/ffi writes `unsafe` ---------------------------------------------

/// Rule: the root manifest is a workspace, and nothing else: it forbids `unsafe`, its members
/// are exactly the crates in the tree, it excludes nothing, and it patches nothing.
/// `crates` is every crate directory the tree walk found, relative to the root.
pub fn check_root_manifest(root_manifest: &str, crates: &[String]) -> Result<(), String> {
    let entries = toml_entries("Cargo.toml", root_manifest, &|table| {
        table.starts_with("profile.")
    })?;
    let refuse =
        |line: usize, why: String| Err(format!("CAUSE: Cargo.toml:{line} {why} (REPO.md, Rules)."));
    let mut forbids = false;
    let mut members: Option<Vec<String>> = None;
    for entry in &entries {
        let key = entry.key.as_str();
        let table = if entry.header {
            key
        } else {
            key.rsplit_once('.').map_or("", |(table, _)| table)
        };
        let known = matches!(
            table,
            "workspace"
                | "workspace.package"
                | "workspace.lints.rust"
                | "workspace.lints.clippy"
                | "workspace.dependencies"
        ) || key.starts_with("workspace.dependencies.")
            || key.starts_with("workspace.lints.rust.")
            || key.starts_with("workspace.lints.clippy.")
            || key.starts_with("profile.");
        if !known {
            return refuse(
                entry.line,
                format!(
                    "sets `{key}`; the root manifest holds only the workspace and build profiles (no [package], [patch] or [replace])"
                ),
            );
        }
        if entry.header {
            continue;
        }
        match key {
            "workspace.members" => {
                let inner = squeezed(&entry.value);
                let Some(list) = inner.strip_prefix('[').and_then(|l| l.strip_suffix(']')) else {
                    return refuse(
                        entry.line,
                        "has a `members` the guard cannot read".to_string(),
                    );
                };
                members = Some(
                    list.split(',')
                        .filter(|m| !m.is_empty())
                        .map(str::to_string)
                        .collect(),
                );
            }
            "workspace.resolver" => {}
            _ if table == "workspace" => {
                return refuse(
                    entry.line,
                    format!(
                        "sets `{key}`; the workspace sets only `resolver` and `members`, and excludes nothing"
                    ),
                );
            }
            // `unsafe_code = "forbid"`, or `{ level = "forbid", ... }`, which the reader
            // records as `unsafe_code.level`.
            "workspace.lints.rust.unsafe_code" | "workspace.lints.rust.unsafe_code.level" => {
                forbids = squeezed(&entry.value) == "forbid";
            }
            _ => {}
        }
    }
    if !forbids {
        return Err("CAUSE: the workspace Cargo.toml no longer sets `unsafe_code = \"forbid\"` under [workspace.lints.rust] (REPO.md, Rules).".to_string());
    }
    let members = members.ok_or(
        "CAUSE: the workspace Cargo.toml has no `members` list the guard can read (REPO.md, Rules)."
            .to_string(),
    )?;
    let matches = |member: &str, dir: &str| match member.strip_suffix("/*") {
        Some(parent) => dir
            .strip_prefix(parent)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|rest| !rest.is_empty() && !rest.contains('/')),
        None => member == dir,
    };
    for member in &members {
        let parent = member.strip_suffix("/*").unwrap_or(member);
        if parent.contains(['*', '?', '[', '{']) {
            return Err(format!(
                "CAUSE: the workspace member `{member}` is a pattern the guard cannot read; use `dir/*` or a plain path (REPO.md, Rules)."
            ));
        }
        if !crates.iter().any(|dir| matches(member, dir)) {
            return Err(format!(
                "CAUSE: the workspace member `{member}` is not, or holds no, crate the guard found in the tree (it skips {SKIPPED:?} and directories named {SKIPPED_NAMES:?} outside a crate), so no rule reaches it (REPO.md, Rules)."
            ));
        }
    }
    for dir in crates {
        if !members.iter().any(|member| matches(member, dir)) {
            return Err(format!(
                "CAUSE: {dir}/Cargo.toml is a crate outside the workspace's `members`, so the workspace lints do not reach it. Add it to `members` (REPO.md, Rules)."
            ));
        }
    }
    check_paths("Cargo.toml", "", &entries, crates)
}

/// Rule: a crate manifest takes the workspace lints (or, for `crates/ffi` only, keeps its own),
/// starts no workspace of its own, is no proc-macro, has no build script, and points every
/// `path` at a crate of the workspace or at source inside itself. `member` is the crate's
/// directory relative to the root; `crates` every crate directory in the tree.
pub fn check_crate_manifest(member: &str, manifest: &str, crates: &[String]) -> Result<(), String> {
    let file = format!("{member}/Cargo.toml");
    let entries = toml_entries(&file, manifest, &is_platform_dependency_table)?;
    let refuse =
        |line: usize, why: &str| Err(format!("CAUSE: {file}:{line} {why} (REPO.md, Rules)."));
    let mut inherits = false;
    let mut own_lints = false;
    for entry in &entries {
        let key = entry.key.as_str();
        let segments: Vec<&str> = key.split('.').collect();
        if segments[0] == "workspace" || key == "package.workspace" {
            return refuse(
                entry.line,
                "starts or names a workspace of its own, which takes the crate out from under the workspace lints. There is one workspace, at the root",
            );
        }
        if segments
            .iter()
            .any(|segment| matches!(*segment, "proc-macro" | "proc_macro"))
        {
            return refuse(
                entry.line,
                "makes a proc-macro crate, whose macros can write `unsafe` or an include for another crate where no text rule sees it",
            );
        }
        if (key == "package.build" && squeezed(&entry.value) != "false") || key == "package.links" {
            return refuse(
                entry.line,
                "gives the crate a build script, which runs at build time with every right the builder has",
            );
        }
        if entry.header {
            continue;
        }
        match key {
            "lints.workspace" => inherits = squeezed(&entry.value) == "true",
            _ if key.starts_with("lints.") => own_lints = true,
            _ => {}
        }
    }
    check_paths(&file, member, &entries, crates)?;
    if member != UNSAFE_CRATE && !(inherits && !own_lints) {
        return Err(format!(
            "CAUSE: {file} does not take the workspace lints alone (`[lints]` with `workspace = true` and no lint table of its own), so `unsafe` is no longer forbidden there. Only {UNSAFE_CRATE} may opt out (REPO.md, Rules)."
        ));
    }
    if member == UNSAFE_CRATE && (inherits || !own_lints) {
        return Err(format!(
            "CAUSE: {UNSAFE_CRATE}/Cargo.toml must keep its own `[lints.rust]` table and not inherit the workspace lints, which forbid the `unsafe` a C ABI needs (REPO.md, Rules)."
        ));
    }
    Ok(())
}

/// True for a platform dependency table, the one place a crate manifest needs a quoted part:
/// `target.'cfg(unix)'.dependencies` (also `dev-` and `build-`, and with a crate name after).
fn is_platform_dependency_table(table: &str) -> bool {
    let Some(rest) = table.strip_prefix("target.") else {
        return false;
    };
    let Some(quote) = rest.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
        return false;
    };
    let Some(end) = rest[1..].find(quote) else {
        return false;
    };
    let after = &rest[1 + end + 1..];
    let Some(after) = after.strip_prefix('.') else {
        return false;
    };
    let mut parts = after.split('.');
    let kind = parts.next().unwrap_or("");
    !after.contains(['"', '\''])
        && matches!(
            kind,
            "dependencies" | "dev-dependencies" | "build-dependencies"
        )
        && parts.count() <= 1
}

/// Rule: no crate has a build script. `files` are the names directly in the crate directory.
pub fn check_no_build_script(member: &str, files: &[String]) -> Result<(), String> {
    if files.iter().any(|name| name == "build.rs") {
        return Err(format!(
            "CAUSE: {member}/build.rs is a build script, which runs at build time with every right the builder has and can hand a file to the compiler. No crate has one (REPO.md, Rules)."
        ));
    }
    Ok(())
}

/// Rule: no cargo config file and no second toolchain file anywhere in the tree. A cargo config
/// can switch the lints off (`--cap-lints allow`), swap the compiler, or replace the test
/// runner with `true`; a `rust-toolchain` file, or a `rust-toolchain.toml` below the root,
/// picks another compiler. `paths` are every file and directory, relative to the root.
pub fn check_tree(paths: &[String]) -> Result<(), String> {
    for path in paths {
        let name = path.rsplit('/').next().unwrap_or(path);
        if path.split('/').any(|part| part == ".cargo") {
            return Err(format!(
                "CAUSE: {path} is a cargo config, which can switch off the workspace lints, swap the compiler or turn every test off. There is none in this repo (REPO.md, Rules)."
            ));
        }
        if name == "rust-toolchain" || (name == "rust-toolchain.toml" && path != name) {
            return Err(format!(
                "CAUSE: {path} picks a toolchain other than the one rust-toolchain.toml at the root pins. There is one toolchain file, at the root (REPO.md, Rules)."
            ));
        }
        if path == ".github/actions" || path.starts_with(".github/actions/") {
            return Err(format!(
                "CAUSE: {path} is a local action, whose steps the guard does not read. Write the step in the workflow (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

/// Rule: no crate exports a macro, since a macro from another crate can wrap `unsafe` for its
/// caller, and `unsafe_code = "forbid"` is not reported inside another crate's macro.
pub fn check_no_exported_macro(file: &str, source: &str) -> Result<(), String> {
    let code = readable(file, source)?;
    if let Some((line, _)) = tokens(&code)
        .into_iter()
        .find(|(_, word)| word == "macro_export")
    {
        return Err(format!(
            "CAUSE: {file}:{line} exports a macro. A macro from one crate can wrap `unsafe` for another, where `unsafe_code = \"forbid\"` does not see it, so no crate exports one (REPO.md, Rules)."
        ));
    }
    Ok(())
}

/// Every rule over one `.rs` file a crate compiles: nothing compiled in, no exported macro,
/// and for the core, nothing that leaves the core. `member` is the crate's directory.
pub fn check_crate_source(member: &str, file: &str, source: &str) -> Result<(), String> {
    check_no_file_compiled_in(file, source)?;
    check_no_exported_macro(file, source)?;
    if member == CORE_CRATE {
        check_core_source(file, source)?;
    }
    Ok(())
}

// ---- Rule 2: the core depends on nothing and does no I/O ---------------------------------

/// The only keys the core's manifest may hold. Anything else could be a dependency, a build
/// script, a binary or another library path, however it is spelled.
pub const CORE_MANIFEST_KEYS: &[&str] = &[
    "package.name",
    "package.version",
    "package.description",
    "package.authors",
    "package.keywords",
    "package.categories",
    "package.readme",
    "package.homepage",
    "package.repository",
    "package.documentation",
    "package.license",
    "package.edition",
    "package.rust-version",
    "package.publish",
    "package.autobins",
    "package.autoexamples",
    "package.autotests",
    "package.autobenches",
    "package.edition.workspace",
    "package.rust-version.workspace",
    "package.license.workspace",
    "package.publish.workspace",
    "package.authors.workspace",
    "package.repository.workspace",
    "package.homepage.workspace",
    "package.documentation.workspace",
    "package.readme.workspace",
    "package.keywords.workspace",
    "package.categories.workspace",
    "package.version.workspace",
    "package.description.workspace",
];

/// Rule: the core crate depends on nothing, dev-dependencies included, and has no build
/// script or binary. Its manifest is a `[package]` table of the keys above and `[lints]` taking
/// the workspace's; every other line is refused.
pub fn check_core_manifest(manifest: &str) -> Result<(), String> {
    let file = format!("{CORE_CRATE}/Cargo.toml");
    let entries = toml_entries(&file, manifest, &|_| false)?;
    for entry in entries {
        let lists = matches!(
            entry.key.as_str(),
            "package.authors" | "package.keywords" | "package.categories"
        );
        let value = entry.value.trim();
        let allowed = if entry.header {
            matches!(entry.key.as_str(), "package" | "lints")
        } else if entry.key == "lints.workspace" {
            value == "true"
        } else {
            CORE_MANIFEST_KEYS.contains(&entry.key.as_str())
                && !value.starts_with('{')
                && (lists || !value.starts_with('['))
        };
        if !allowed {
            return Err(format!(
                "CAUSE: {file}:{} sets `{}`, which the core may not have. The core depends on nothing, dev-dependencies included, and has no build script; its manifest holds only its name and the workspace's settings (REPO.md, Rules).",
                entry.line, entry.key
            ));
        }
    }
    Ok(())
}

/// What may sit directly in `crates/core`.
pub const CORE_ENTRIES: &[&str] = &["Cargo.toml", "src", "tests"];

/// Rule: the core is one library and its tests. `top` are the names directly in
/// `crates/core`, `src` the names directly in `crates/core/src`. A `src/main.rs`, `src/bin/`,
/// `examples/`, `benches/` or `build.rs` would each be a crate root with the standard library.
pub fn check_core_layout(top: &[String], src: &[String]) -> Result<(), String> {
    if let Some(name) = top
        .iter()
        .find(|name| !CORE_ENTRIES.contains(&name.as_str()))
    {
        return Err(format!(
            "CAUSE: {CORE_CRATE}/{name} is not one of {CORE_ENTRIES:?}, the only things the core holds: cargo builds build.rs, examples/ and benches/ with the standard library, and no rule reads anything else (REPO.md, Rules)."
        ));
    }
    if let Some(name) = src.iter().find(|name| *name == "main.rs" || *name == "bin") {
        return Err(format!(
            "CAUSE: {CORE_CRATE}/src/{name} is a binary, which cargo builds with the standard library. The core is a library only; a program over it goes in crates/cli (REPO.md, Rules)."
        ));
    }
    Ok(())
}

// ---- Reading Rust source -----------------------------------------------------------------

/// Rust source with comments and the insides of string and character literals replaced by
/// spaces. Line breaks are kept, so a position still names the same line.
pub fn code_only(source: &str) -> String {
    scan(source).0
}

/// `code_only`, and the first place the reader could not be sure it reads the source as rustc
/// does: an unclosed literal or comment, or a raw string straight after a `'` or a `#`.
fn scan(source: &str) -> (String, Option<(usize, &'static str)>) {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let mut problem = None;
    let line_at = |at: usize| {
        chars[..at.min(chars.len())]
            .iter()
            .filter(|c| **c == '\n')
            .count()
            + 1
    };
    let blank = |out: &mut String, c: char| out.push(if c == '\n' { '\n' } else { ' ' });
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let start = i;
            let mut depth = 0usize;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        closed = true;
                        break;
                    }
                } else {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
            }
            if !closed {
                problem.get_or_insert((line_at(start), "opens a block comment it never closes"));
            }
        } else if c == 'r' && starts_raw_string(&chars, i) {
            let start = if i > 0 && matches!(chars[i - 1], 'b' | 'c') {
                i - 1
            } else {
                i
            };
            if start > 0 && matches!(chars[start - 1], '\'' | '#') {
                problem.get_or_insert((
                    line_at(i),
                    "has a raw string straight after a `'` or `#`, which the guard may read differently from rustc",
                ));
            }
            i += 1;
            out.push(' ');
            let mut hashes = 0;
            while chars.get(i) == Some(&'#') {
                hashes += 1;
                out.push(' ');
                i += 1;
            }
            out.push('"');
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '"' && (0..hashes).all(|k| chars.get(i + 1 + k) == Some(&'#')) {
                    out.push('"');
                    for _ in 0..hashes {
                        out.push(' ');
                    }
                    i += 1 + hashes;
                    closed = true;
                    break;
                }
                blank(&mut out, chars[i]);
                i += 1;
            }
            if !closed {
                problem.get_or_insert((line_at(start), "opens a raw string it never closes"));
            }
        } else if c == '"' {
            let start = i;
            out.push('"');
            i += 1;
            let mut closed = false;
            while i < chars.len() {
                if chars[i] == '\\' {
                    out.push(' ');
                    i += 1;
                    if i < chars.len() {
                        blank(&mut out, chars[i]);
                        i += 1;
                    }
                } else if chars[i] == '"' {
                    out.push('"');
                    i += 1;
                    closed = true;
                    break;
                } else {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
            }
            if !closed {
                problem.get_or_insert((line_at(start), "opens a string it never closes"));
            }
        } else if c == '\'' {
            // A character literal is `'x'` or `'\...'`; anything else is a lifetime or label.
            let literal_end = if next == Some('\\') {
                // Skip the escaped character, then run to the closing quote on this line.
                (i + 3..chars.len())
                    .take_while(|&k| chars[k] != '\n')
                    .find(|&k| chars[k] == '\'')
            } else if chars.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            match literal_end {
                Some(end) => {
                    out.push('\'');
                    for _ in i + 1..end {
                        out.push(' ');
                    }
                    out.push('\'');
                    i = end + 1;
                }
                None => {
                    out.push('\'');
                    i += 1;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    (out, problem)
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// True when the `r` at `i` opens a raw string: `r"`, `r#"`, also after a `b` or `c` prefix,
/// and not as the last letter of a longer name.
fn starts_raw_string(chars: &[char], i: usize) -> bool {
    let mut k = i + 1;
    while chars.get(k) == Some(&'#') {
        k += 1;
    }
    if chars.get(k) != Some(&'"') {
        return false;
    }
    let before = |back: usize| i.checked_sub(back).map(|at| chars[at]);
    match before(1) {
        None => true,
        Some('b' | 'c') => !before(2).is_some_and(is_ident_char),
        Some(c) => !is_ident_char(c),
    }
}

/// The source blanked by `code_only`, or a refusal when the guard cannot be sure it reads the
/// file as rustc does. rustc drops a first line that starts with `#!` and is not an inner
/// attribute (`#![...]`), and it drops a byte-order mark; the guard refuses both.
fn readable(file: &str, source: &str) -> Result<String, String> {
    let refuse = |line: usize, why: &str| {
        Err(format!(
            "CAUSE: {file}:{line} {why}. The guard has to read source the way rustc does; write it plainly (REPO.md, Rules)."
        ))
    };
    if source.starts_with('\u{feff}') {
        return refuse(1, "starts with a byte-order mark");
    }
    if source.starts_with("#!") && !source.starts_with("#![") {
        return refuse(
            1,
            "starts with `#!` not followed by `[`, which rustc reads as a shebang line and drops",
        );
    }
    let (code, problem) = scan(source);
    match problem {
        Some((line, why)) => refuse(line, why),
        None => Ok(code),
    }
}

/// The identifiers and punctuation of blanked source, each with its line number (from 1).
fn tokens(code: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut line = 1;
    let mut chars = code.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\n' {
            line += 1;
        } else if is_ident_char(c) {
            let mut word = String::from(c);
            while let Some(&more) = chars.peek() {
                if !is_ident_char(more) {
                    break;
                }
                word.push(more);
                chars.next();
            }
            found.push((line, word));
        } else if c == ':' && chars.peek() == Some(&':') {
            chars.next();
            found.push((line, "::".to_string()));
        } else if !c.is_whitespace() {
            found.push((line, c.to_string()));
        }
    }
    found
}

fn sequence_at(tokens: &[(usize, String)], at: usize, wanted: &[&str]) -> bool {
    wanted
        .iter()
        .enumerate()
        .all(|(k, word)| tokens.get(at + k).is_some_and(|(_, found)| found == word))
}

/// The token after `at`, as text.
fn text_at(tokens: &[(usize, String)], at: usize) -> Option<&str> {
    tokens.get(at).map(|(_, word)| word.as_str())
}

/// Rule: the core is built without the standard library. `lib_rs` must open, after its doc
/// comment, with `#![no_std]`, unconditionally. (CI also builds it for a target with no
/// standard library, which no spelling gets round.)
pub fn check_core_is_no_std(lib_rs: &str) -> Result<(), String> {
    let file = format!("{CORE_CRATE}/src/lib.rs");
    let tokens = tokens(&readable(&file, lib_rs)?);
    if sequence_at(&tokens, 0, &["#", "!", "[", "no_std", "]"]) {
        Ok(())
    } else {
        Err(format!(
            "CAUSE: {file} does not open with `#![no_std]`. Without the standard library the core has no file, clock, thread or socket to use, which is what keeps it free of I/O and building for wasm32-unknown-unknown (REPO.md, Rules)."
        ))
    }
}

/// Names that compile a file into the program, or assemble one in. They are refused as
/// names, so a renamed import (`use std::include as pull;`) is refused at the import.
pub const FILE_READERS: &[&str] = &[
    "include",
    "include_bytes",
    "include_str",
    "global_asm",
    "asm",
    "naked_asm",
];

/// True when the name at `at` is only a field or binding (`x.include`, `include: bool`).
fn is_field(tokens: &[(usize, String)], at: usize) -> bool {
    (at > 0 && text_at(tokens, at - 1) == Some(".")) || text_at(tokens, at + 1) == Some(":")
}

/// The first `#[...]` or `#![...]` attribute with `path` anywhere inside it, by line.
fn path_attribute(tokens: &[(usize, String)]) -> Option<usize> {
    for at in 0..tokens.len() {
        if text_at(tokens, at) != Some("#") {
            continue;
        }
        let open = if text_at(tokens, at + 1) == Some("!") {
            at + 2
        } else {
            at + 1
        };
        if text_at(tokens, open) != Some("[") {
            continue;
        }
        let mut depth = 0usize;
        for (line, word) in &tokens[open..] {
            match word.as_str() {
                "[" => depth += 1,
                "]" => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                "path" => return Some(*line),
                _ => {}
            }
        }
    }
    None
}

/// Rule: no crate compiles a file in, so the lexicon stays a separate work loaded at run time.
/// Applies to every `.rs` a crate compiles outside its `tests/`: the include macros and the
/// assembler macros are refused by name, wherever they appear, and so is a `#[path]`, which
/// can make a file outside the crate, or one the guard does not read, part of it. It cannot
/// catch data pasted into source by hand.
pub fn check_no_file_compiled_in(file: &str, source: &str) -> Result<(), String> {
    let tokens = tokens(&readable(file, source)?);
    for (at, (line, word)) in tokens.iter().enumerate() {
        if FILE_READERS.contains(&word.as_str()) && !is_field(&tokens, at) {
            return Err(format!(
                "CAUSE: {file}:{line} uses `{word}`, which can compile a file into the program. The lexicon and other data are loaded as bytes at run time and never compiled in (REPO.md, Licences)."
            ));
        }
    }
    if let Some(line) = path_attribute(&tokens) {
        return Err(format!(
            "CAUSE: {file}:{line} has `path` in an attribute (`#[path]`), which can make a file from outside the crate, or one the guard does not read, part of it. Only tests/ may do that (REPO.md, Rules)."
        ));
    }
    Ok(())
}

/// Rule: the core's source cannot leave the core. Everything `check_no_file_compiled_in`
/// refuses is refused; `extern` is refused but for the two lines `lib.rs` needs at its top
/// level (`extern crate alloc;` and, for tests only, `#[cfg(test)] extern crate std;`); and
/// `env!` and `option_env!`, which read the builder's environment, are refused under any name.
/// Comments and string contents are not looked at. A run-time `std::env` call in a test is not
/// a build-time read and is left to the compiler.
pub fn check_core_source(file: &str, source: &str) -> Result<(), String> {
    check_no_file_compiled_in(file, source)?;
    let tokens = tokens(&readable(file, source)?);
    let refuse = |line: usize, what: &str| {
        Err(format!(
            "CAUSE: {file}:{line} {what}. The core is `no_std` and self-contained; the host does I/O and passes the result in (REPO.md, Rules)."
        ))
    };
    let is_lib = file.ends_with("src/lib.rs");
    let mut depth = 0i32;
    for (at, (line, word)) in tokens.iter().enumerate() {
        match word.as_str() {
            "{" | "(" | "[" => depth += 1,
            "}" | ")" | "]" => depth -= 1,
            "extern" => {
                let alloc = sequence_at(&tokens, at, &["extern", "crate", "alloc", ";"]);
                let test_std = sequence_at(&tokens, at, &["extern", "crate", "std", ";"])
                    && at >= 7
                    && sequence_at(&tokens, at - 7, &["#", "[", "cfg", "(", "test", ")", "]"]);
                if !(is_lib && depth == 0 && (alloc || test_std)) {
                    return refuse(
                        *line,
                        "uses `extern`, which can bring in the standard library, another crate or a C function; only `extern crate alloc;` and `#[cfg(test)] extern crate std;` at the top level of lib.rs are allowed",
                    );
                }
            }
            "option_env" => {
                return refuse(
                    *line,
                    "uses `option_env`, which reads the builder's environment at build time",
                );
            }
            "env"
                if text_at(&tokens, at + 1) == Some("as")
                    || (text_at(&tokens, at + 1) == Some("!")
                        && text_at(&tokens, at + 2) != Some("=")) =>
            {
                return refuse(
                    *line,
                    "uses the `env` macro, which reads the builder's environment at build time",
                );
            }
            _ => {}
        }
    }
    Ok(())
}

// ---- Rule 4: CI uses the pinned toolchain, and only that ---------------------------------

/// The `channel = "..."` of a rust-toolchain.toml.
pub fn toolchain_channel(toolchain: &str) -> Option<String> {
    let entries = toml_entries("rust-toolchain.toml", toolchain, &|_| false).ok()?;
    entries
        .iter()
        .find(|entry| entry.key == "toolchain.channel")
        .map(|entry| unquoted(&entry.value).to_string())
}

/// Rule: rust-toolchain.toml names a channel, components and targets, and nothing else (a
/// `path` there would point at a compiler of any kind).
pub fn check_toolchain_file(toolchain: &str) -> Result<(), String> {
    let entries = toml_entries("rust-toolchain.toml", toolchain, &|_| false)?;
    for entry in &entries {
        let known = matches!(
            entry.key.as_str(),
            "toolchain"
                | "toolchain.channel"
                | "toolchain.components"
                | "toolchain.targets"
                | "toolchain.profile"
        );
        if !known {
            return Err(format!(
                "CAUSE: rust-toolchain.toml:{} sets `{}`; it names only a channel, its components and targets (REPO.md, Rules).",
                entry.line, entry.key
            ));
        }
    }
    toolchain_channel(toolchain)
        .map(|_| ())
        .ok_or("CAUSE: rust-toolchain.toml has no `channel` under `[toolchain]`.".to_string())
}

/// The actions a workflow may use, exactly, in lower case. A job-level `uses:` may also call
/// a workflow in `.github/workflows/`, which the guard reads the same way. ops owns the list.
pub const ALLOWED_ACTIONS: &[&str] = &[
    "actions/checkout@v4",
    "actions/checkout@v5",
    "actions/upload-artifact@v4",
    "dtolnay/rust-toolchain@master",
    "swatinem/rust-cache@v2",
];

/// The actions on that list that build no Rust, so a job of only these needs no toolchain.
const NO_RUST_ACTIONS: &[&str] = &[
    "actions/checkout@v4",
    "actions/checkout@v5",
    "actions/upload-artifact@v4",
];

/// The container images a job may run in, exactly.
pub const ALLOWED_CONTAINERS: &[&str] = &["archlinux:base-devel"];

/// The commands a `run:` may start with. A script from the repo (`./ci/test.sh`, `bash x`)
/// is refused, and so is a command that writes or moves files (`cp`, `mv`, `tee`), so
/// everything a workflow runs is on a line the guard reads. The exception is cmake, which runs
/// fcitx5/CMakeLists.txt; the CMake files go through the same line rule. ops owns the list.
pub const ALLOWED_COMMANDS: &[&str] = &[
    "cargo",
    "rustup",
    "cmake",
    "ctest",
    "echo",
    "printf",
    "exit",
    "true",
    "false",
    "test",
    "[",
    "set",
    "cd",
    "for",
    "done",
    "fi",
    "git",
    "chmod",
    "ls",
    "cat",
    "mkdir",
    "shellcheck",
    "pacman",
    "apt-get",
    "apt",
    "dnf",
    "yum",
    "apk",
    "zypper",
];

/// Commands that build Rust; a job that runs none of them need not install the toolchain.
const RUST_COMMANDS: &[&str] = &["cargo", "rustup", "cmake", "ctest"];

/// Words before the command itself.
const COMMAND_PREFIXES: &[&str] = &[
    "sudo", "do", "then", "else", "elif", "if", "while", "until", "!", "time", "{", "}",
];

const TOP_KEYS: &[&str] = &[
    "name",
    "run-name",
    "on",
    "permissions",
    "env",
    "concurrency",
    "jobs",
];
const JOB_KEYS: &[&str] = &[
    "name",
    "runs-on",
    "container",
    "permissions",
    "needs",
    "env",
    "steps",
    "timeout-minutes",
    "strategy",
    "uses",
    "with",
    "secrets",
];
const STEP_KEYS: &[&str] = &[
    "name",
    "id",
    "uses",
    "with",
    "run",
    "env",
    "timeout-minutes",
];

/// The Rust tools whose next word, when it starts with `+`, picks a toolchain.
const RUST_TOOLS: &[&str] = &[
    "cargo",
    "rustc",
    "rustup",
    "rustfmt",
    "rustdoc",
    "clippy-driver",
    "cargo-clippy",
];

/// What `rustup` may be asked to do; anything else (`default`, `override`, `run`, `update`,
/// `toolchain link`, ...) picks or changes a toolchain.
const RUSTUP_SUBCOMMANDS: &[&[&str]] = &[
    &["show"],
    &["which"],
    &["--version"],
    &["-V"],
    &["toolchain", "install"],
    &["toolchain", "list"],
    &["target", "add"],
    &["target", "list"],
    &["component", "add"],
    &["component", "list"],
];

const PACKAGE_TOOLS: &[&str] = &[
    "pacman", "apt", "apt-get", "aptitude", "dnf", "yum", "apk", "zypper", "brew", "snap", "nix",
    "nix-env", "port", "emerge", "pkg", "conda", "mamba",
];

/// Text that, anywhere on a line, sets a toolchain, the compiler's flags, cargo's config or
/// the environment of later steps.
const LINE_REFUSED: &[&str] = &[
    "rustflags",
    "cap-lints",
    "github_env",
    "github_path",
    "--config",
    "rustup-init",
    "sh.rustup.rs",
    "--default-toolchain",
    "toolchains/",
    ".rustup/",
];

/// Environment variables starting with `RUST` or `CARGO_` that may be set.
const ALLOWED_ENV: &[&str] = &[
    "RUST_BACKTRACE",
    "RUST_LOG",
    "RUST_TEST_THREADS",
    "CARGO_TARGET_DIR",
    "CARGO_TERM_COLOR",
    "CARGO_INCREMENTAL",
    "CARGO_NET_RETRY",
];

/// Every value given to a `toolchain` key on a line, in block or flow style.
fn toolchain_values(code: &str) -> Vec<String> {
    let mut values = Vec::new();
    for (at, _) in code.match_indices("toolchain") {
        let before = code[..at].chars().next_back();
        if before.is_some_and(|c| is_ident_char(c) || c == '-' || c == '/') {
            continue;
        }
        let rest = &code[at + "toolchain".len()..];
        let Some(value) = rest.trim_start().strip_prefix(':') else {
            continue;
        };
        let value: String = value
            .trim_start()
            .chars()
            .take_while(|c| !c.is_whitespace() && !matches!(c, ',' | '}' | ']'))
            .collect();
        values.push(value);
    }
    values
}

/// The names set on a line: `NAME=...` (shell), `NAME: ...` (YAML key), and
/// `(NAME, ...)` or `[NAME] = ...` (a Gradle script's `environment`).
fn assigned_names(code: &str) -> Vec<String> {
    let chars: Vec<char> = code.chars().collect();
    let mut names = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if is_ident_char(chars[at]) && (at == 0 || !is_ident_char(chars[at - 1])) {
            let start = at;
            while at < chars.len() && is_ident_char(chars[at]) {
                at += 1;
            }
            let after_dash = start > 0 && chars[start - 1] == '-';
            let mut next = at;
            while chars.get(next) == Some(&' ') {
                next += 1;
            }
            let mut before = start;
            while before > 0 && chars[before - 1] == ' ' {
                before -= 1;
            }
            let opened = before.checked_sub(1).map(|at| chars[at]);
            // A Gradle script sets a variable as `environment("NAME", value)` or
            // `environment["NAME"] = value`; quotes are already gone here.
            let called = opened == Some('(') && chars.get(next) == Some(&',');
            let indexed = opened == Some('[') && chars.get(next) == Some(&']');
            if called
                || indexed
                || (!after_dash
                    && matches!(chars.get(next), Some('=' | ':'))
                    && !matches!(chars.get(next + 1), Some(':' | '=')))
            {
                names.push(chars[start..at].iter().collect());
            }
        } else {
            at += 1;
        }
    }
    names
}

fn is_separator(word: &str) -> bool {
    matches!(word, ";" | "|" | "&" | "{" | "}" | "(" | ")")
}

/// True for a package that brings a Rust compiler of its own (rustup itself is fine).
fn is_compiler_package(package: &str) -> bool {
    let name = package.split(['=', ':']).next().unwrap_or(package);
    name != "rustup" && (name.starts_with("rust") || name.starts_with("cargo"))
}

/// What is wrong with one line of a workflow or build file, if anything, as the middle of a
/// CAUSE line. The line is read without regard to case, quotes or backslashes, so
/// `"RUSTUP_TOOL""CHAIN"` is one word. A line that is only a comment is not read.
fn line_offence(line: &str, channel: &str) -> Option<String> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let pinned = format!(
        ", but rust-toolchain.toml pins {channel} and everything CI runs must use exactly that"
    );
    let clean: String = line
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '"' | '\'' | '`' | '\\'))
        .collect();
    if let Some(value) = toolchain_values(&clean).into_iter().find(|v| v != channel) {
        return Some(format!("installs Rust `{value}`{pinned}"));
    }
    if let Some(found) = LINE_REFUSED.iter().find(|text| clean.contains(**text)) {
        return Some(format!(
            "has `{found}`, which can pick a toolchain, set the compiler's flags or cargo's config, or change the environment of later steps (LINE_REFUSED in ci/guard/src/lib.rs)"
        ));
    }
    for name in assigned_names(&clean) {
        let name = name.to_uppercase();
        let rusty = (name.starts_with("RUST") && name.len() > 4) || name.starts_with("CARGO_");
        if rusty && !ALLOWED_ENV.contains(&name.as_str()) {
            return Some(format!(
                "sets `{name}`, which can change the compiler or how cargo runs. To allow a variable that does not, add it to ALLOWED_ENV in ci/guard/src/lib.rs (owner: ops)"
            ));
        }
        if name.starts_with("GIT_") {
            return Some(format!(
                "sets `{name}`; git reads its config and the programs it runs from `GIT_*` variables"
            ));
        }
    }
    let mut spaced = String::new();
    for c in clean.chars() {
        if is_separator(&c.to_string()) {
            spaced.push(' ');
            spaced.push(c);
            spaced.push(' ');
        } else if c == ',' {
            // Arguments in a list, as a Gradle script gives a command: `cargo, +nightly`.
            spaced.push(' ');
        } else {
            spaced.push(c);
        }
    }
    let words: Vec<&str> = spaced.split_whitespace().collect();
    for (at, word) in words.iter().enumerate() {
        let value = word.rsplit('=').next().unwrap_or(word);
        let base = value.rsplit('/').next().unwrap_or(value);
        if RUST_TOOLS.contains(&base) {
            if value.contains('/') {
                return Some(format!(
                    "runs `{value}`, a Rust tool named by its path{pinned}"
                ));
            }
            if let Some(next) = words.get(at + 1).filter(|next| next.starts_with('+')) {
                return Some(format!(
                    "has `{base} {next}`, a toolchain picked on the command line{pinned}"
                ));
            }
            if let Some(next) = words.get(at + 1).filter(|next| next.contains('$')) {
                return Some(format!(
                    "has `{base} {next}`, a word the shell fills in after a Rust tool, which can pick a toolchain (`+nightly`){pinned}"
                ));
            }
        }
        if *word == "rustup" {
            let rest: Vec<&str> = words[at + 1..]
                .iter()
                .take_while(|w| !is_separator(w))
                .copied()
                .collect();
            let args: Vec<&str> = rest
                .iter()
                .skip_while(|w| w.starts_with('-') && !matches!(**w, "--version" | "-v"))
                .copied()
                .collect();
            if args.is_empty() {
                continue;
            }
            let Some(sub) = RUSTUP_SUBCOMMANDS.iter().find(|sub| {
                sub.iter()
                    .enumerate()
                    .all(|(k, w)| args.get(k).is_some_and(|a| a.eq_ignore_ascii_case(w)))
            }) else {
                return Some(format!(
                    "has `rustup {}`, which can pick or change a toolchain{pinned}",
                    args.join(" ")
                ));
            };
            if *sub == ["toolchain", "install"] {
                // Options that take a value: the value is not a toolchain name.
                let mut names = Vec::new();
                let mut options = args[2..].iter();
                while let Some(arg) = options.next() {
                    if matches!(*arg, "--profile" | "-c" | "--component" | "-t" | "--target") {
                        options.next();
                    } else if !arg.starts_with('-') {
                        names.push(*arg);
                    }
                }
                if let Some(name) = names.first() {
                    return Some(format!(
                        "has `rustup toolchain install {name}`; a bare `rustup toolchain install` installs what rust-toolchain.toml names{pinned}"
                    ));
                }
            }
        }
        if PACKAGE_TOOLS.contains(word)
            && let Some(package) = words[at + 1..]
                .iter()
                .take_while(|w| !is_separator(w))
                .find(|w| is_compiler_package(w))
        {
            return Some(format!(
                "installs the package `{package}`, a compiler of its own{pinned}"
            ));
        }
    }
    None
}

/// The lines of a file as the shell reads them: a line ending in `\` joined with the next.
/// Each comes with the number of its first line. A line that starts as a comment is never
/// joined with the next, as in the shell, where a backslash in a comment is only text.
fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut open = false;
    for (number, line) in text.lines().enumerate() {
        let trimmed = line.trim_end();
        let (body, continues) = match trimmed.strip_suffix('\\') {
            Some(body) => (body, true),
            None => (trimmed, false),
        };
        match found.last_mut() {
            Some((_, last)) if open => {
                last.push(' ');
                last.push_str(body.trim_start());
            }
            _ => found.push((number + 1, body.to_string())),
        }
        let comment = found
            .last()
            .is_some_and(|(_, last)| last.trim_start().starts_with('#'));
        open = continues && !comment;
    }
    found
}

/// Rule: a build file CI runs (fcitx5/CMakeLists.txt, any `.cmake`) picks no toolchain.
pub fn check_build_file(file: &str, toolchain: &str, text: &str) -> Result<(), String> {
    let channel = toolchain_channel(toolchain)
        .ok_or("CAUSE: rust-toolchain.toml has no `channel` under `[toolchain]`.".to_string())?;
    for (number, line) in logical_lines(text) {
        if let Some(offence) = line_offence(&line, &channel) {
            return Err(format!(
                "CAUSE: {file}:{number} {offence} (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

/// Rule: mise.toml installs no Rust of its own; rustup and rust-toolchain.toml do that.
pub fn check_mise(toolchain: &str, mise: &str) -> Result<(), String> {
    check_build_file("mise.toml", toolchain, mise)?;
    let entries = toml_entries("mise.toml", mise, &|_| true)?;
    if let Some(entry) = entries.iter().find(|entry| {
        matches!(
            entry.key.to_lowercase().as_str(),
            "tools.rust" | "tools.cargo"
        )
    }) {
        return Err(format!(
            "CAUSE: mise.toml:{} installs Rust through mise, beside the toolchain rust-toolchain.toml pins (REPO.md, Rules).",
            entry.line
        ));
    }
    Ok(())
}

/// One line of a workflow, as the structure reader sees it.
struct YamlLine<'a> {
    number: usize,
    indent: usize,
    /// The line without its indent and without a trailing comment.
    code: &'a str,
}

fn yaml_lines(workflow: &str) -> Vec<YamlLine<'_>> {
    workflow
        .lines()
        .enumerate()
        .filter_map(|(number, line)| {
            let trimmed = line.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                return None;
            }
            let code = trimmed
                .find(" #")
                .map_or(trimmed, |at| &trimmed[..at])
                .trim_end();
            Some(YamlLine {
                number: number + 1,
                indent: line.len() - trimmed.len(),
                code,
            })
        })
        .collect()
}

/// `key: value` of a structure line, when the key is a plain name.
fn yaml_key_value(code: &str) -> Option<(&str, &str)> {
    let (key, value) = code.split_once(':')?;
    let plain = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    plain.then(|| (key, value.trim()))
}

/// A step, as the guard reads it.
#[derive(Default)]
struct Step {
    /// The action and the number of its `uses:` line.
    uses: Option<(usize, String)>,
    /// The `run:` value and the number of its first line; a block's lines joined by newlines.
    run: Option<(usize, String)>,
    /// `toolchain:` values given under `with:`.
    with_toolchain: Vec<String>,
}

/// A job, as the guard reads it.
struct Job {
    name: String,
    line: usize,
    uses: Option<String>,
    steps: Vec<Step>,
}

/// The jobs of a workflow, or a refusal at the first line whose shape the guard does not know.
fn workflow_jobs(file: &str, workflow: &str) -> Result<Vec<Job>, String> {
    let refuse = |line: usize, why: &str| {
        Err(format!(
            "CAUSE: {file}:{line} {why}. The guard reads only the plain shape of a workflow; anything else is refused (REPO.md, Rules)."
        ))
    };
    if workflow.contains('\t') {
        return refuse(1, "has a tab");
    }
    let lines = yaml_lines(workflow);
    for line in &lines {
        if line.indent == 0 && matches!(line.code, "---" | "...") {
            return refuse(line.number, "starts a second YAML document");
        }
        if line.code.contains("<<:")
            || line.code.contains(": &")
            || line.code.contains(": *")
            || line.code.starts_with("- &")
            || line.code.starts_with("- *")
            || line.code.starts_with('&')
            || line.code.starts_with('*')
        {
            return refuse(line.number, "has a YAML anchor, alias or merge key");
        }
    }
    let mut jobs: Vec<Job> = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let line = &lines[at];
        if line.indent != 0 {
            at += 1;
            continue;
        }
        let Some((key, _)) = yaml_key_value(line.code).filter(|(key, _)| TOP_KEYS.contains(key))
        else {
            return refuse(
                line.number,
                "has a top-level key that is not one of name, on, permissions, env, concurrency, jobs",
            );
        };
        at += 1;
        if key != "jobs" {
            continue;
        }
        while at < lines.len() && lines[at].indent > 0 {
            let header = &lines[at];
            let name_ok = header.indent == 2
                && header.code.ends_with(':')
                && header.code[..header.code.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
            if !name_ok {
                return refuse(
                    header.number,
                    "is not a job header the guard can read (`  name:` at two spaces)",
                );
            }
            let mut job = Job {
                name: header.code.trim_end_matches(':').to_string(),
                line: header.number,
                uses: None,
                steps: Vec::new(),
            };
            at += 1;
            while at < lines.len() && lines[at].indent > 2 {
                let line = &lines[at];
                if line.indent != 4 {
                    return refuse(line.number, "is not a job key at four spaces");
                }
                if line.code.starts_with('-') {
                    return refuse(
                        line.number,
                        "is a list item at the indent of the job's keys; indent the steps two spaces more than `steps:`",
                    );
                }
                let Some((key, value)) = yaml_key_value(line.code) else {
                    return refuse(line.number, "is not a `key: value` line");
                };
                if !JOB_KEYS.contains(&key) {
                    return refuse(
                        line.number,
                        &format!(
                            "sets the job key `{key}`, which is not on the guard's list (no `if`, `continue-on-error`, `defaults` or `services`)"
                        ),
                    );
                }
                if value.starts_with(['{', '[']) && !matches!(key, "needs" | "runs-on") {
                    return refuse(line.number, "writes a job key in flow style");
                }
                if matches!(value, ">" | ">-" | ">+") {
                    return refuse(line.number, "folds a value over lines");
                }
                match key {
                    "uses" => job.uses = Some(unquoted(value).to_string()),
                    "container" if !ALLOWED_CONTAINERS.contains(&unquoted(value)) => {
                        return refuse(
                            line.number,
                            &format!(
                                "runs the job in a container that is not one of ALLOWED_CONTAINERS {ALLOWED_CONTAINERS:?} in ci/guard/src/lib.rs (owner: ops)"
                            ),
                        );
                    }
                    _ => {}
                }
                at += 1;
                if key != "steps" {
                    while at < lines.len() && lines[at].indent > 4 {
                        at += 1;
                    }
                    continue;
                }
                if !value.is_empty() {
                    return refuse(line.number, "writes `steps` other than as a block list");
                }
                let Some(first) = lines.get(at).filter(|l| l.indent > 4) else {
                    continue;
                };
                let item = first.indent;
                while at < lines.len() && lines[at].indent > 4 {
                    let line = &lines[at];
                    let Some(rest) = line.code.strip_prefix("- ").filter(|_| line.indent == item)
                    else {
                        return refuse(
                            line.number,
                            "is not a step (`- key: value`) at the indent of the first step",
                        );
                    };
                    let mut step = Step::default();
                    let mut entry = Some((line.number, rest));
                    at += 1;
                    let key_indent = item + 2;
                    while let Some((number, code)) = entry.take() {
                        let Some((key, value)) = yaml_key_value(code) else {
                            return refuse(number, "is not a `key: value` line");
                        };
                        if !STEP_KEYS.contains(&key) {
                            return refuse(
                                number,
                                &format!(
                                    "sets the step key `{key}`, which is not on the guard's list (no `if`, `continue-on-error`, `shell` or `working-directory`)"
                                ),
                            );
                        }
                        if value.starts_with(['{', '[', '&', '*'])
                            || matches!(value, ">" | ">-" | ">+")
                        {
                            return refuse(number, "writes a step key in flow or folded style");
                        }
                        let mut children = Vec::new();
                        while at < lines.len() && lines[at].indent > key_indent {
                            children.push(&lines[at]);
                            at += 1;
                        }
                        match key {
                            "uses" => step.uses = Some((number, unquoted(value).to_string())),
                            "run" if matches!(value, "|" | "|-" | "|+") => {
                                let block = workflow
                                    .lines()
                                    .skip(number)
                                    .take(children.last().map_or(0, |last| last.number - number))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                step.run = Some((number + 1, block));
                            }
                            "run" if !children.is_empty() => {
                                return refuse(number, "spreads a plain `run:` value over lines");
                            }
                            "run" => step.run = Some((number, value.to_string())),
                            "with" => {
                                for child in &children {
                                    if let Some((name, value)) = yaml_key_value(child.code)
                                        && name.eq_ignore_ascii_case("toolchain")
                                    {
                                        step.with_toolchain.push(unquoted(value).to_string());
                                    }
                                }
                            }
                            _ => {}
                        }
                        if let Some(next) = lines.get(at).filter(|l| l.indent == key_indent) {
                            entry = Some((next.number, next.code));
                            at += 1;
                        } else if let Some(next) =
                            lines.get(at).filter(|l| l.indent > 4 && l.indent != item)
                        {
                            return refuse(
                                next.number,
                                "is at an indent the guard does not expect in a step",
                            );
                        }
                    }
                    job.steps.push(step);
                }
            }
            jobs.push(job);
        }
    }
    if jobs.is_empty() {
        return refuse(1, "has no job the guard can read under `jobs:`");
    }
    Ok(jobs)
}

/// The words of a shell script as it is being read: each word as written (`raw`, quotes and
/// backslashes kept) and as the shell passes it on (`text`).
#[derive(Default)]
struct ShellReader {
    commands: Vec<(usize, Vec<(String, String)>)>,
    words: Vec<(String, String)>,
    raw: String,
    text: String,
    in_word: bool,
    command_line: usize,
}

impl ShellReader {
    fn push(&mut self, raw: char, text: Option<char>, line: usize) {
        if !self.in_word {
            self.in_word = true;
            if self.words.is_empty() {
                self.command_line = line;
            }
        }
        self.raw.push(raw);
        self.text.extend(text);
    }

    fn end_word(&mut self) {
        if self.in_word {
            self.words.push((
                std::mem::take(&mut self.raw),
                std::mem::take(&mut self.text),
            ));
            self.in_word = false;
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.words.is_empty() {
            self.commands
                .push((self.command_line, std::mem::take(&mut self.words)));
        }
    }
}

/// Where a `run:` may send output: nowhere, or the step summary GitHub shows.
const REDIRECT_TARGETS: &[&str] = &[
    "/dev/null",
    "$GITHUB_STEP_SUMMARY",
    "\"$GITHUB_STEP_SUMMARY\"",
    "${GITHUB_STEP_SUMMARY}",
    "\"${GITHUB_STEP_SUMMARY}\"",
];

/// True for a word that sets a variable for the command after it (`NAME=value`).
fn is_assignment(raw: &str) -> bool {
    raw.split_once('=').is_some_and(|(name, _)| {
        name.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(is_ident_char)
    })
}

/// A command's words with the number of its first line.
type Command = (usize, Vec<String>);

/// The simple commands of a shell script, read as the shell reads them: quotes, backslashes,
/// comments (a `#` that starts a word), line continuations and redirections. Each command is
/// its words, quotes removed, after prefixes such as `sudo`, `{` and `VAR=value`, with the
/// number of its first line. A script the guard cannot read that way is refused.
fn commands(first_line: usize, script: &str) -> Result<Vec<Command>, (usize, String)> {
    for (k, line) in script.lines().enumerate() {
        if ["$(", "`", "<(", ">(", "${{", "$'"]
            .iter()
            .any(|text| line.contains(text))
        {
            return Err((
                first_line + k,
                "substitutes a command or an expression into the line, so the guard cannot see what it runs".to_string(),
            ));
        }
    }
    let chars: Vec<char> = script.chars().collect();
    let mut reader = ShellReader::default();
    let mut line = first_line;
    let mut i = 0;
    let open_quote = |line: usize| {
        Err((
            line,
            "leaves a quote open, so the guard cannot see what it runs".to_string(),
        ))
    };
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match c {
            '\n' => {
                reader.end_command();
                line += 1;
                i += 1;
            }
            '\\' => {
                match next {
                    Some('\n') => line += 1,
                    Some(escaped) => {
                        reader.push('\\', None, line);
                        reader.push(escaped, Some(escaped), line);
                    }
                    None => {}
                }
                i += 2;
            }
            '\'' => {
                reader.push('\'', None, line);
                i += 1;
                loop {
                    match chars.get(i) {
                        None => return open_quote(line),
                        Some('\'') => break,
                        Some(&inside) => {
                            line += usize::from(inside == '\n');
                            reader.push(inside, Some(inside), line);
                        }
                    }
                    i += 1;
                }
                reader.push('\'', None, line);
                i += 1;
            }
            '"' => {
                reader.push('"', None, line);
                i += 1;
                loop {
                    match (chars.get(i), chars.get(i + 1)) {
                        (None, _) => return open_quote(line),
                        (Some('"'), _) => break,
                        (Some('\\'), Some('\n')) => {
                            line += 1;
                            i += 2;
                        }
                        (Some('\\'), Some(&escaped)) if matches!(escaped, '"' | '\\' | '$') => {
                            reader.push('\\', None, line);
                            reader.push(escaped, Some(escaped), line);
                            i += 2;
                        }
                        (Some(&inside), _) => {
                            line += usize::from(inside == '\n');
                            reader.push(inside, Some(inside), line);
                            i += 1;
                        }
                    }
                }
                reader.push('"', None, line);
                i += 1;
            }
            '#' if !reader.in_word => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            ' ' | '\t' | '\r' => {
                reader.end_word();
                i += 1;
            }
            ';' | '&' | '|' | '(' | ')' => {
                reader.end_command();
                i += 1;
            }
            '>' | '<' => {
                // A word of digits straight before is the descriptor (`2>`), not an argument.
                if reader.in_word && reader.raw.chars().all(|d| d.is_ascii_digit()) {
                    reader.raw.clear();
                    reader.text.clear();
                    reader.in_word = false;
                } else {
                    reader.end_word();
                }
                while matches!(chars.get(i), Some('>' | '<' | '|')) {
                    i += 1;
                }
                if chars.get(i) == Some(&'&') {
                    // `>&2`, `2>&1`: one descriptor copied to another.
                    i += 1;
                    if !matches!(chars.get(i), Some('0'..='9' | '-')) {
                        return Err((
                            line,
                            "redirects to something the guard cannot read".to_string(),
                        ));
                    }
                    while matches!(chars.get(i), Some('0'..='9' | '-')) {
                        i += 1;
                    }
                    continue;
                }
                while matches!(chars.get(i), Some(' ' | '\t')) {
                    i += 1;
                }
                let start = i;
                while i < chars.len() && !" \t\r\n;&|()<>".contains(chars[i]) {
                    i += 1;
                }
                let target: String = chars[start..i].iter().collect();
                if c == '>' && !REDIRECT_TARGETS.contains(&target.as_str()) {
                    return Err((
                        line,
                        format!(
                            "writes to `{target}`; a `run:` may write only to {REDIRECT_TARGETS:?}, since a file written in CI is one the guard never read"
                        ),
                    ));
                }
            }
            _ => {
                reader.push(c, Some(c), line);
                i += 1;
            }
        }
    }
    reader.end_command();
    Ok(reader
        .commands
        .into_iter()
        .filter_map(|(line, words)| {
            let words: Vec<String> = words
                .into_iter()
                .skip_while(|(raw, _)| {
                    COMMAND_PREFIXES.contains(&raw.as_str()) || is_assignment(raw)
                })
                .map(|(_, text)| text)
                .collect();
            (!words.is_empty()).then_some((line, words))
        })
        .collect())
}

/// What git may be asked to do in a workflow. Anything else, and any option before the
/// subcommand (`git -c alias.x='!script' x`), can make git run a program.
pub const GIT_SUBCOMMANDS: &[&str] = &[
    "fetch",
    "log",
    "diff",
    "status",
    "show",
    "rev-parse",
    "describe",
    "ls-files",
    "--version",
];

/// The options cmake and ctest may be given in a workflow; their values are not options.
/// Anything else (`cmake -E`, `cmake -P`, `cmake -C`, `--toolchain`, `ctest -S`,
/// `ctest --build-and-test`) can run a script or a program the guard does not read.
pub const CMAKE_OPTIONS: &[&str] = &[
    "-S",
    "-B",
    "--build",
    "--install",
    "--version",
    "-j",
    "--parallel",
    "--target",
    "-G",
    "--prefix",
    "-DCMAKE_BUILD_TYPE",
    "-DCMAKE_INSTALL_PREFIX",
];
pub const CTEST_OPTIONS: &[&str] = &[
    "--test-dir",
    "--output-on-failure",
    "-j",
    "--parallel",
    "-R",
    "-E",
    "-L",
    "-LE",
    "-V",
    "-VV",
    "--verbose",
    "--timeout",
    "--stop-on-failure",
    "--no-tests",
];

/// What is wrong with the arguments of one command of a `run:`, if anything.
fn arguments_offence(words: &[String]) -> Option<String> {
    let (command, args) = words.split_first()?;
    let listed = |options: &[&str], arg: &str| {
        let name = arg.split('=').next().unwrap_or(arg);
        options.iter().any(|option| {
            name == *option || (matches!(*option, "-S" | "-B" | "-j") && name.starts_with(option))
        })
    };
    match command.as_str() {
        "git" => {
            let sub = args.first().map_or("", String::as_str);
            (!GIT_SUBCOMMANDS.contains(&sub)).then(|| {
                format!(
                    "runs `git {sub}`, which is not one of GIT_SUBCOMMANDS in ci/guard/src/lib.rs; git's options and its other subcommands can run a program (owner: ops)"
                )
            })
        }
        "cmake" | "ctest" => {
            let options = if command == "cmake" {
                CMAKE_OPTIONS
            } else {
                CTEST_OPTIONS
            };
            let constant = if command == "cmake" {
                "CMAKE_OPTIONS"
            } else {
                "CTEST_OPTIONS"
            };
            args.iter()
                .find(|arg| arg.starts_with('-') && !listed(options, arg))
                .map(|arg| {
                    format!(
                        "runs `{command} {arg}`, an option not on {constant} in ci/guard/src/lib.rs; some options run a script the guard does not read (owner: ops)"
                    )
                })
        }
        _ => None,
    }
}

/// True when a `run:` value is exactly `command`, alone or with the usual
/// `|| { echo "CAUSE: ..."; exit 1; }` after it.
fn runs_exactly(run: &str, command: &str) -> bool {
    let Some(rest) = run.trim().strip_prefix(command) else {
        return false;
    };
    let rest = rest.trim();
    if rest.is_empty() {
        return true;
    }
    rest.strip_prefix("|| { echo \"")
        .and_then(|r| r.strip_suffix("\"; exit 1; }"))
        .is_some_and(|message| !message.contains('"'))
}

/// The commands ci.yml must run, each as a `run:` of its own: the whole test suite (the guard
/// included), the core built with no standard library, and the core built for the browser.
pub const REQUIRED_RUNS: &[&str] = &[
    "cargo test --workspace",
    "cargo build -p kunchai-core --lib --target x86_64-unknown-none",
    "cargo build -p kunchai-core --target wasm32-unknown-unknown",
];

/// Rule: every job of a workflow that builds Rust installs exactly the toolchain the repo
/// pins, and nothing in the workflow picks another. `file` is the workflow's path.
///
/// A job counts as pinned only by a `dtolnay/rust-toolchain@master` step with
/// `toolchain: "<channel>"` under its `with:`, or a step whose `run:` is a bare
/// `rustup toolchain install`. Actions, containers, the first word of every command and the
/// options of git, cmake and ctest come from fixed lists; every line but a whole-line comment
/// goes through the toolchain line rule.
pub fn check_workflow(file: &str, toolchain: &str, workflow: &str) -> Result<(), String> {
    let channel = toolchain_channel(toolchain)
        .ok_or("CAUSE: rust-toolchain.toml has no `channel` under `[toolchain]`.".to_string())?;
    for (number, line) in logical_lines(workflow) {
        if let Some(offence) = line_offence(&line, &channel) {
            return Err(format!(
                "CAUSE: {file}:{number} {offence} (REPO.md, Rules)."
            ));
        }
    }
    for job in workflow_jobs(file, workflow)? {
        let refuse =
            |line: usize, why: String| Err(format!("CAUSE: {file}:{line} {why} (REPO.md, Rules)."));
        if let Some(called) = &job.uses {
            let local = called
                .strip_prefix("./.github/workflows/")
                .is_some_and(|name| {
                    !name.contains('/') && (name.ends_with(".yml") || name.ends_with(".yaml"))
                });
            if !local {
                return refuse(
                    job.line,
                    format!(
                        "has the job `{}` call `{called}`; a job may call only a workflow in .github/workflows/, which the guard reads too",
                        job.name
                    ),
                );
            }
            continue;
        }
        let mut pinned = false;
        let mut builds_rust = false;
        for step in &job.steps {
            if let Some((uses_line, action)) = &step.uses {
                let lower = action.to_lowercase();
                if !ALLOWED_ACTIONS.contains(&lower.as_str()) {
                    return refuse(
                        *uses_line,
                        format!(
                            "has the job `{}` use `{action}`, which is not on ALLOWED_ACTIONS {ALLOWED_ACTIONS:?} in ci/guard/src/lib.rs. An action runs code the guard does not read; to allow one, add it there (owner: ops)",
                            job.name
                        ),
                    );
                }
                if !NO_RUST_ACTIONS.contains(&lower.as_str()) {
                    builds_rust = true;
                }
                if action.eq_ignore_ascii_case("dtolnay/rust-toolchain@master")
                    && step.with_toolchain.contains(&channel)
                {
                    pinned = true;
                }
            }
            if let Some((number, run)) = &step.run {
                let found = match commands(*number, run) {
                    Ok(found) => found,
                    Err((line, why)) => {
                        return refuse(line, why);
                    }
                };
                for (line, words) in found {
                    let command = words[0].as_str();
                    if !ALLOWED_COMMANDS.contains(&command) {
                        return refuse(
                            line,
                            format!(
                                "runs `{command}`, which is not on ALLOWED_COMMANDS in ci/guard/src/lib.rs. A script from the repo, or a command that writes or moves files (cp, mv, tee), is not run from CI, so everything CI runs is on a line the guard reads; to allow a command that is neither, add it there (owner: ops)"
                            ),
                        );
                    }
                    if let Some(offence) = arguments_offence(&words) {
                        return refuse(line, offence);
                    }
                    builds_rust |= RUST_COMMANDS.contains(&command);
                }
                let words: Vec<&str> = run.split_whitespace().collect();
                if words.len() >= 3 && words[..3] == ["rustup", "toolchain", "install"] {
                    pinned = true;
                }
            }
        }
        if builds_rust && !pinned {
            return refuse(
                job.line,
                format!(
                    "has the job `{}`, which builds Rust without installing {channel}. It needs a `dtolnay/rust-toolchain@master` step with `toolchain: \"{channel}\"`, or a step `run: rustup toolchain install`, which reads rust-toolchain.toml",
                    job.name
                ),
            );
        }
    }
    Ok(())
}

/// Rule: ci.yml still runs the checks the repo leans on, each as its own `run:` with nothing
/// excluded or skipped: the whole test suite, the core built with no standard library, and
/// the core built for wasm32-unknown-unknown.
pub fn check_ci_runs_the_checks(workflow: &str) -> Result<(), String> {
    let jobs = workflow_jobs(".github/workflows/ci.yml", workflow)?;
    let runs: Vec<&str> = jobs
        .iter()
        .flat_map(|job| &job.steps)
        .filter_map(|step| step.run.as_ref().map(|(_, run)| run.as_str()))
        .collect();
    for wanted in REQUIRED_RUNS {
        if !runs.iter().any(|run| runs_exactly(run, wanted)) {
            return Err(format!(
                "CAUSE: .github/workflows/ci.yml has no step `run: {wanted}` (alone, or with `|| {{ echo \"CAUSE: ...\"; exit 1; }}` after it). CI must run it with nothing excluded or skipped (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

// ---- Rule 5: every data snapshot says where it came from ---------------------------------

/// The cells of a Markdown table row. A `\|` is part of a cell, not a border.
fn cells(row: &str) -> Vec<String> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let row = row
        .strip_suffix('|')
        .filter(|r| !r.ends_with('\\'))
        .unwrap_or(row);
    let mut found = Vec::new();
    let mut cell = String::new();
    let mut chars = row.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'|') {
            cell.push('|');
            chars.next();
        } else if c == '|' {
            found.push(cell.trim().to_string());
            cell.clear();
        } else {
            cell.push(c);
        }
    }
    found.push(cell.trim().to_string());
    found
}

fn has_date(cell: &str) -> bool {
    cell.as_bytes().windows(10).any(|window| {
        let digits = window.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        });
        let number = |range: std::ops::Range<usize>| {
            std::str::from_utf8(&window[range])
                .ok()
                .and_then(|s| s.parse::<u32>().ok())
        };
        digits
            && number(5..7).is_some_and(|m| (1..=12).contains(&m))
            && number(8..10).is_some_and(|d| (1..=31).contains(&d))
    })
}

/// A 64-digit hex run that is not a filler (one digit repeated, or a few in a pattern).
fn has_sha256(cell: &str) -> bool {
    cell.split(|c: char| !c.is_ascii_hexdigit())
        .filter(|run| run.len() == 64)
        .any(|run| {
            let mut seen: Vec<char> = run.to_lowercase().chars().collect();
            seen.sort_unstable();
            seen.dedup();
            seen.len() >= 8
        })
}

/// An origin that links an upstream file: `<https://host.tld/...>`.
fn has_https_link(cell: &str) -> bool {
    cell.split("<https://").skip(1).any(|rest| {
        let Some(link) = rest.split('>').next() else {
            return false;
        };
        let host = link.split('/').next().unwrap_or("");
        rest.contains('>')
            && link.contains('/')
            && host.contains('.')
            && !link.contains(char::is_whitespace)
    })
}

/// The licences a snapshot may carry, as SOURCES.md writes them.
pub const LICENCES: &[&str] = &["CC0-1.0", "CC BY-SA 4.0", "CC BY-SA 3.0", "MIT"];

/// Words that, as a whole cell, mark it as not filled in.
const PLACEHOLDERS: &[&str] = &["todo", "tbd", "unknown", "n/a", "fixme", "xxx", "-"];

/// True for a cell that is not filled in: a placeholder word as the whole cell, or a `?`
/// outside a link (`<https://host/file?raw=true>` is a link, not a question).
fn is_placeholder(cell: &str) -> bool {
    let mut outside = String::new();
    let mut in_link = false;
    for c in cell.chars() {
        match c {
            '<' => in_link = true,
            '>' => in_link = false,
            _ if !in_link => outside.push(c),
            _ => {}
        }
    }
    let whole = cell
        .trim()
        .trim_matches(|c: char| matches!(c, '`' | '*' | '_' | '.' | ' '))
        .to_lowercase();
    outside.contains('?') || PLACEHOLDERS.contains(&whole.as_str())
}

/// Rule: every data snapshot has a row in the table of data/SOURCES.md that says where it
/// came from. A row for a downloaded file links the upstream file (`<https://...>`), gives the
/// day it was fetched, the upstream file's SHA-256, a licence from `LICENCES`, and a Command
/// that writes `data/sources/<file>`; a row for a file written by hand says so, names only that
/// file, says `not downloaded` and `none` for the hash, and gives a licence. A mention in prose,
/// a row of placeholders, or a name added to another file's row does not count.
pub fn check_sources_recorded(files: &[String], sources_md: &str) -> Result<(), String> {
    let lines: Vec<&str> = sources_md.lines().collect();
    let is_row = |line: &str| line.trim_start().starts_with('|');
    let header_at = lines
        .iter()
        .position(|line| is_row(line) && cells(line).first().map(String::as_str) == Some("File"))
        .ok_or(
            "CAUSE: data/SOURCES.md has no table whose first column is `File` (REPO.md, Rules)."
                .to_string(),
        )?;
    let header = cells(lines[header_at]);
    let column = |wanted: &str| {
        header
            .iter()
            .position(|name| name.contains(wanted))
            .ok_or(format!(
                "CAUSE: the table in data/SOURCES.md has no `{wanted}` column (REPO.md, Rules)."
            ))
    };
    let (origin, downloaded, sha, licence, command) = (
        column("Origin")?,
        column("Downloaded")?,
        column("SHA-256")?,
        column("Licence")?,
        column("Command")?,
    );
    // Only the rows of that table: they end at the first line that is not a row.
    let rows: Vec<Vec<String>> = lines[header_at + 1..]
        .iter()
        .take_while(|line| is_row(line))
        .map(|line| cells(line))
        .collect();
    let names_of = |row: &Vec<String>| -> Vec<String> {
        row.first()
            .map(|first| {
                first
                    .split(',')
                    .map(|part| part.trim().trim_matches('`').to_string())
                    .collect()
            })
            .unwrap_or_default()
    };
    for file in files {
        let refuse = |problem: &str| {
            Err(format!(
                "CAUSE: the row for `{file}` in data/SOURCES.md is not filled in: {problem} (REPO.md, Rules)."
            ))
        };
        let matching: Vec<&Vec<String>> = rows
            .iter()
            .filter(|row| {
                row.first().is_some_and(|first| {
                    first
                        .split(',')
                        .any(|part| part.trim() == format!("`{file}`"))
                })
            })
            .collect();
        let row = match matching.as_slice() {
            [] => {
                return Err(format!(
                    "CAUSE: data/sources/{file} has no row in the table of data/SOURCES.md. Every snapshot gets a row that starts with `{file}` and gives its origin, date, SHA-256 and licence, or says it was written by hand (REPO.md, Rules)."
                ));
            }
            [row] => *row,
            _ => return refuse("it has more than one row"),
        };
        let cell = |at: usize| row.get(at).map(String::as_str).unwrap_or("");
        let filler = row.iter().take(command).any(|cell| is_placeholder(cell));
        let by_hand = cell(origin).starts_with("Written by hand");
        let names_a_licence = LICENCES.iter().any(|name| cell(licence).contains(name));
        let problem = if filler {
            Some("a cell holds a placeholder (`?`, TODO, TBD, Unknown, N/A)".to_string())
        } else if by_hand && names_of(row).len() != 1 {
            Some("a row written by hand names one file".to_string())
        } else if by_hand && cell(downloaded) != "not downloaded" {
            Some("a file written by hand says `not downloaded` under Downloaded".to_string())
        } else if by_hand && !cell(sha).starts_with("none") {
            Some("a file written by hand says `none` under SHA-256".to_string())
        } else if !by_hand && !has_https_link(cell(origin)) {
            Some(
                "Origin gives neither a link `<https://host/...>` nor `Written by hand`"
                    .to_string(),
            )
        } else if !by_hand && !has_date(cell(downloaded)) {
            Some("Downloaded has no date written as YYYY-MM-DD".to_string())
        } else if !by_hand && !has_sha256(cell(sha)) {
            Some("SHA-256 has no 64-digit hash of the upstream file".to_string())
        } else if !by_hand && !cell(command).contains(&format!("data/sources/{file}")) {
            Some(format!("Command does not write `data/sources/{file}`"))
        } else if !names_a_licence {
            Some(format!("Licence names none of {LICENCES:?}"))
        } else {
            None
        };
        if let Some(problem) = problem {
            return refuse(&problem);
        }
    }
    Ok(())
}

/// What may sit directly in `data/`. `raw/` and `lexicon.bin` are git-ignored: the upstream
/// files and the built lexicon.
pub const DATA_ENTRIES: &[&str] = &[
    "ATTRIBUTION.md",
    "LICENSE",
    "SOURCES.md",
    "sources",
    "raw",
    "lexicon.bin",
];

/// Rule: data lives in `data/sources/`, one file per snapshot and no directories there, so
/// every file the build can read has a row of its own. `data` are the names directly in
/// `data/`; `sources` the names in `data/sources/`, each with whether it is a directory.
pub fn check_data_layout(data: &[String], sources: &[(String, bool)]) -> Result<(), String> {
    if let Some(name) = data
        .iter()
        .find(|name| !DATA_ENTRIES.contains(&name.as_str()))
    {
        return Err(format!(
            "CAUSE: data/{name} is not one of {DATA_ENTRIES:?}. A snapshot goes in data/sources/ with a row in data/SOURCES.md (REPO.md, Rules)."
        ));
    }
    if let Some((name, _)) = sources.iter().find(|(_, is_dir)| *is_dir) {
        return Err(format!(
            "CAUSE: data/sources/{name} is a directory. data/sources/ holds files only, each with a row of its own in data/SOURCES.md (REPO.md, Rules)."
        ));
    }
    Ok(())
}

// ---- Reading the tree --------------------------------------------------------------------

/// Directories, relative to the root, that hold build output and no source of ours: cargo's,
/// the addon's CMake build, git's, and the Android build's (Gradle's caches and outputs, the
/// Kotlin daemon's, and CMake's `.cxx`).
pub const SKIPPED: &[&str] = &[
    "target",
    "fcitx5/build",
    ".git",
    "android/.gradle",
    "android/.kotlin",
    "android/build",
    "android/app/build",
    "android/app/.cxx",
];

/// Whether a file of the tree is a build file that can run a Rust tool, and so goes through
/// [`check_build_file`]: a CMake file, which cmake runs, or a Gradle build script, which runs
/// cargo for the Android app.
pub fn is_build_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name == "CMakeLists.txt" || name.ends_with(".cmake") || name.ends_with(".gradle.kts")
}

/// Directories, by name, that a tool outside Rust makes and git ignores (a Python venv, npm's
/// packages). They are skipped outside a crate only: no crate, workspace member or path
/// dependency can sit in one, since the guard would not have found it.
pub const SKIPPED_NAMES: &[&str] = &[".venv", "node_modules", "__pycache__"];

fn walk(
    root: &Path,
    dir: &Path,
    in_crate: bool,
    found: &mut Vec<PathBuf>,
    links: &mut Vec<PathBuf>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let in_crate = in_crate || (dir != root && dir.join("Cargo.toml").is_file());
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
        // An editor's lock file (Emacs writes `.#name` as a link while a file is edited).
        if is_link && name.starts_with(".#") {
            continue;
        }
        if is_link {
            links.push(path.clone());
        }
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir
            && (SKIPPED.contains(&shown(root, &path).as_str())
                || (!in_crate && SKIPPED_NAMES.contains(&name.as_str())))
        {
            continue;
        }
        found.push(path.clone());
        if is_dir {
            walk(root, &path, in_crate, found, links);
        }
    }
}

fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

fn sorted(root: &Path, paths: &[PathBuf]) -> Vec<String> {
    let mut paths: Vec<String> = paths.iter().map(|path| shown(root, path)).collect();
    paths.sort();
    paths
}

/// Every file and directory in the tree, relative to the root, sorted; `SKIPPED` and
/// `SKIPPED_NAMES` left out.
pub fn tree() -> Vec<String> {
    tree_at(&root())
}

/// `tree` for the directory `root`.
pub fn tree_at(root: &Path) -> Vec<String> {
    let mut found = Vec::new();
    walk(root, root, false, &mut found, &mut Vec::new());
    sorted(root, &found)
}

/// Every symbolic link in the tree, relative to the root, sorted, but an editor's lock file.
pub fn symlinks() -> Vec<String> {
    symlinks_at(&root())
}

/// `symlinks` for the directory `root`.
pub fn symlinks_at(root: &Path) -> Vec<String> {
    let mut links = Vec::new();
    walk(root, root, false, &mut Vec::new(), &mut links);
    sorted(root, &links)
}

/// Rule: the tree has no symbolic link. The guard does not follow one, and cargo, rustc and
/// CI do, so a crate, a source file or a workflow behind a link would be read by them and
/// not by the guard.
pub fn check_no_symlinks(links: &[String]) -> Result<(), String> {
    match links.first() {
        Some(link) => Err(format!(
            "CAUSE: {link} is a symbolic link. The guard does not follow links, and cargo and CI do, so what it points at would escape every rule. Copy the file instead (REPO.md, Rules)."
        )),
        None => Ok(()),
    }
}

/// The names directly in a directory of the tree, sorted, each with whether it is a directory.
pub fn entries(dir: &str) -> Vec<(String, bool)> {
    let mut found: Vec<(String, bool)> = fs::read_dir(root().join(dir))
        .map(|entries| {
            entries
                .flatten()
                .map(|entry| {
                    let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
                    (entry.file_name().to_string_lossy().to_string(), is_dir)
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// The text of a file, by its path relative to the root.
pub fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|e| panic!("CAUSE: cannot read {path}: {e}"))
}

/// Every crate in the repository: its directory relative to the root, and its manifest text.
/// Found by walking the whole tree, not from the workspace member list, so a crate added
/// anywhere is checked.
pub fn crate_manifests() -> Vec<(String, String)> {
    tree()
        .into_iter()
        .filter_map(|path| path.strip_suffix("/Cargo.toml").map(str::to_string))
        .map(|dir| {
            let text = read(&format!("{dir}/Cargo.toml"));
            (dir, text)
        })
        .collect()
}

/// Every `.rs` file a crate compiles outside its `tests/`: everything under the crate
/// directory but that. `dir` is relative to the root.
pub fn crate_sources(dir: &str) -> Vec<(String, String)> {
    let prefix = format!("{dir}/");
    let tests = format!("{dir}/tests/");
    tree()
        .into_iter()
        .filter(|path| {
            path.starts_with(&prefix) && !path.starts_with(&tests) && path.ends_with(".rs")
        })
        .map(|path| {
            let text = read(&path);
            (path, text)
        })
        .collect()
}
