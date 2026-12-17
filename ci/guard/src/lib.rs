//! The repo's rules as functions over file text, so each can be run on the real tree
//! (`tests/workspace.rs`) and on a case built to break it (`tests/break_it.rs`).
//!
//! A refusal is a `CAUSE:` line that names what broke and where the rule is written.
//! Every rule fails closed: text it cannot read as the plain form it expects is refused.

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

/// The lines of one `[section]` of a TOML file, without comments or blank lines.
pub fn section<'a>(toml: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    let mut inside = false;
    let mut lines = Vec::new();
    for line in toml.lines() {
        let line = without_toml_comment(line).trim();
        if line.starts_with('[') {
            inside = line == header;
        } else if inside && !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

/// True when a crate manifest takes the workspace lints, `unsafe_code = "forbid"` among them.
pub fn inherits_workspace_lints(manifest: &str) -> bool {
    section(manifest, "lints")
        .iter()
        .any(|line| line.replace(' ', "") == "workspace=true")
}

/// Rule: every crate takes the workspace lints, except `crates/ffi`, which must not pretend to.
/// `member` is the crate's directory relative to the repo root.
pub fn check_lints(member: &str, manifest: &str) -> Result<(), String> {
    let inherits = inherits_workspace_lints(manifest);
    match (member == UNSAFE_CRATE, inherits) {
        (false, true) | (true, false) => Ok(()),
        (false, false) => Err(format!(
            "CAUSE: {member}/Cargo.toml does not set `[lints]` with `workspace = true`, so `unsafe` is no longer forbidden there. Only {UNSAFE_CRATE} may opt out (REPO.md, Rules)."
        )),
        (true, true) => Err(format!(
            "CAUSE: {UNSAFE_CRATE}/Cargo.toml inherits the workspace lints, which forbid the `unsafe` a C ABI needs. It keeps its own `[lints.rust]` table (REPO.md, Rules)."
        )),
    }
}

/// Rule: the core crate depends on nothing, so nothing can pull I/O or a platform into it.
///
/// The word `dependencies` may not appear in its manifest at all, in any table or key, so no
/// way of spelling a dependency gets through; tests of the core use the standard library only.
/// A backslash is refused too, since TOML can spell a key with escapes.
pub fn check_core_has_no_dependencies(manifest: &str) -> Result<(), String> {
    for (number, line) in manifest.lines().enumerate() {
        let code = without_toml_comment(line);
        let offence = if code.contains("dependencies") {
            "names a dependency table or key"
        } else if code.contains('\\') {
            "holds a backslash, which can hide a key"
        } else {
            continue;
        };
        return Err(format!(
            "CAUSE: {CORE_CRATE}/Cargo.toml:{} {offence} (`{}`). The core depends on nothing, dev-dependencies included (REPO.md, Rules).",
            number + 1,
            code.trim()
        ));
    }
    Ok(())
}

/// The parts of `std` the core may name. None of them reads a file, a clock, the environment
/// or a socket, or starts a thread. Add a module here only if that stays true of it.
pub const STD_ALLOWED: &[&str] = &[
    "array",
    "ascii",
    "borrow",
    "boxed",
    "cell",
    "char",
    "cmp",
    "collections",
    "convert",
    "default",
    "error",
    "f32",
    "f64",
    "fmt",
    "hash",
    "iter",
    "marker",
    "mem",
    "num",
    "ops",
    "option",
    "rc",
    "result",
    "slice",
    "str",
    "string",
    "vec",
];

/// Macros the core may not call: each reads a file or the environment at build time, or
/// writes to the terminal at run time.
pub const MACROS_REFUSED: &[&str] = &[
    "include",
    "include_bytes",
    "include_str",
    "env",
    "option_env",
    "print",
    "println",
    "eprint",
    "eprintln",
    "dbg",
];

/// Rust source with comments and the insides of string and character literals replaced by
/// spaces. Line breaks are kept, so a position still names the same line.
pub fn code_only(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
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
            let mut depth = 0usize;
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
                        break;
                    }
                } else {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
            }
        } else if c == 'r' && is_raw_string_start(&chars, i) && !is_ident_char(prev(&chars, i)) {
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
            while i < chars.len() {
                if chars[i] == '"' && (0..hashes).all(|k| chars.get(i + 1 + k) == Some(&'#')) {
                    out.push('"');
                    for _ in 0..hashes {
                        out.push(' ');
                    }
                    i += 1 + hashes;
                    break;
                }
                blank(&mut out, chars[i]);
                i += 1;
            }
        } else if c == '"' {
            out.push('"');
            i += 1;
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
                    break;
                } else {
                    blank(&mut out, chars[i]);
                    i += 1;
                }
            }
        } else if c == '\'' {
            // A character literal is `'x'` or `'\...'`; anything else is a lifetime or label.
            let literal_end = if next == Some('\\') {
                (i + 2..chars.len().min(i + 12))
                    .find(|&k| chars[k] == '\'' && !(k == i + 2 && chars[k - 1] == '\\'))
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
    out
}

fn prev(chars: &[char], i: usize) -> char {
    if i == 0 { ' ' } else { chars[i - 1] }
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_raw_string_start(chars: &[char], i: usize) -> bool {
    let mut k = i + 1;
    while chars.get(k) == Some(&'#') {
        k += 1;
    }
    chars.get(k) == Some(&'"')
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

/// Rule: the core does no I/O and asks the host for nothing. Returns the first offence.
///
/// Every mention of `std` must be a written-out path into an allowed module
/// (`std::collections::BTreeMap`). A grouped import, a rename or a bare `std` is refused, because
/// each can reach `std::fs` without spelling it. `extern` and the macros that read files or
/// print are refused as well. Comments and string contents are not looked at.
pub fn check_core_source(file: &str, source: &str) -> Result<(), String> {
    let tokens = tokens(&code_only(source));
    let text = |at: usize| tokens.get(at).map(|(_, word)| word.as_str());
    let refuse = |line: usize, what: String| {
        Err(format!(
            "CAUSE: {file}:{line} {what}. The core does no I/O and must build for wasm32-unknown-unknown; the host does this and passes the result in (REPO.md, Rules)."
        ))
    };
    for (at, (line, word)) in tokens.iter().enumerate() {
        match word.as_str() {
            "std" => {
                let module = if text(at + 1) == Some("::") {
                    text(at + 2)
                } else {
                    None
                };
                match module {
                    Some(module) if STD_ALLOWED.contains(&module) => {}
                    Some(module) if module.chars().all(is_ident_char) => {
                        return refuse(
                            *line,
                            format!(
                                "uses `std::{module}`, which is not on the list of allowed modules (ci/guard/src/lib.rs, STD_ALLOWED)"
                            ),
                        );
                    }
                    _ => {
                        return refuse(*line, "names `std` without a written-out path such as `std::collections::BTreeMap`; a grouped import or a rename can reach any module".to_string());
                    }
                }
            }
            "extern" => {
                return refuse(
                    *line,
                    "uses `extern`, which can bring in another crate or a C function".to_string(),
                );
            }
            name if MACROS_REFUSED.contains(&name) && text(at + 1) == Some("!") => {
                return refuse(
                    *line,
                    format!(
                        "calls `{name}!`, which reads a file or the environment at build time or writes to the terminal"
                    ),
                );
            }
            _ => {}
        }
    }
    Ok(())
}

/// Rule: no crate compiles a file's bytes in, so the lexicon stays a separate work loaded at
/// run time. Applies to every crate's `src/`.
pub fn check_no_bytes_compiled_in(file: &str, source: &str) -> Result<(), String> {
    let tokens = tokens(&code_only(source));
    for (at, (line, word)) in tokens.iter().enumerate() {
        if word == "include_bytes" && tokens.get(at + 1).is_some_and(|(_, next)| next == "!") {
            return Err(format!(
                "CAUSE: {file}:{line} calls `include_bytes!`. The lexicon and other data are loaded as bytes at run time and never compiled in (REPO.md, Licences)."
            ));
        }
    }
    Ok(())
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

/// The `channel = "..."` of a rust-toolchain.toml.
pub fn toolchain_channel(toolchain: &str) -> Option<String> {
    section(toolchain, "toolchain").iter().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "channel").then(|| unquoted(value).to_string())
    })
}

/// A YAML line without its comment (`#` at the start or after a space).
fn without_yaml_comment(line: &str) -> &str {
    if line.trim_start().starts_with('#') {
        return "";
    }
    line.find(" #").map_or(line, |at| &line[..at])
}

/// Ways a workflow can pick a toolchain other than the pinned one.
const TOOLCHAIN_OVERRIDES: &[&str] = &[
    "rustup default",
    "rustup override",
    "rustup update",
    "rustup install",
    "cargo +",
    "RUSTUP_TOOLCHAIN",
];

/// Rule: CI installs the toolchain the repo pins, in every job, and nothing else.
pub fn check_ci_toolchain(toolchain: &str, workflow: &str) -> Result<(), String> {
    let channel = toolchain_channel(toolchain)
        .ok_or("CAUSE: rust-toolchain.toml has no `channel` under `[toolchain]`.".to_string())?;
    let mut installs = 0;
    for (number, line) in workflow.lines().enumerate() {
        let code = without_yaml_comment(line).trim_end();
        let at = number + 1;
        if let Some(value) = code.trim().strip_prefix("toolchain:") {
            let value = unquoted(value);
            if value != channel {
                return Err(format!(
                    "CAUSE: .github/workflows/ci.yml:{at} installs Rust `{value}`, but rust-toolchain.toml pins {channel}."
                ));
            }
            installs += 1;
        }
        if let Some((_, reference)) = code.split_once("dtolnay/rust-toolchain@")
            && reference.trim() != "master"
        {
            return Err(format!(
                "CAUSE: .github/workflows/ci.yml:{at} uses dtolnay/rust-toolchain@{}, which picks its own toolchain. Use @master with `toolchain: \"{channel}\"`.",
                reference.trim()
            ));
        }
        // A bare `rustup toolchain install` installs what rust-toolchain.toml pins; one with
        // an argument installs something else.
        let names_a_toolchain = code.split("rustup toolchain install").skip(1).any(|rest| {
            !rest.trim_start().is_empty() && !rest.trim_start().starts_with(['|', '&', ';'])
        });
        let found = TOOLCHAIN_OVERRIDES
            .iter()
            .find(|text| code.contains(**text))
            .copied()
            .or(names_a_toolchain.then_some("rustup toolchain install <name>"));
        if let Some(found) = found {
            return Err(format!(
                "CAUSE: .github/workflows/ci.yml:{at} has `{found}`, which can pick a toolchain other than the {channel} that rust-toolchain.toml pins."
            ));
        }
    }
    if installs == 0 {
        return Err(format!(
            "CAUSE: .github/workflows/ci.yml has no `toolchain: \"{channel}\"` line, so it does not install the channel rust-toolchain.toml pins."
        ));
    }
    Ok(())
}

/// The columns every row of the table in data/SOURCES.md must fill in.
pub const SOURCE_COLUMNS: &[&str] = &["Origin", "Downloaded", "SHA-256", "Licence"];

fn cells(row: &str) -> Vec<&str> {
    row.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

/// Rule: every data snapshot has a row in the table of data/SOURCES.md, with its origin, the
/// date it was fetched, the upstream hash and its licence filled in. A mention in prose does
/// not count.
pub fn check_sources_recorded(files: &[String], sources_md: &str) -> Result<(), String> {
    let rows: Vec<Vec<&str>> = sources_md
        .lines()
        .filter(|line| line.trim_start().starts_with('|'))
        .map(cells)
        .collect();
    let header = rows.iter().find(|row| row.first() == Some(&"File")).ok_or(
        "CAUSE: data/SOURCES.md has no table whose first column is `File` (REPO.md, Rules)."
            .to_string(),
    )?;
    let mut columns = Vec::new();
    for wanted in SOURCE_COLUMNS {
        let at = header
            .iter()
            .position(|name| name.contains(wanted))
            .ok_or(format!(
                "CAUSE: the table in data/SOURCES.md has no `{wanted}` column (REPO.md, Rules)."
            ))?;
        columns.push((wanted, at));
    }
    for file in files {
        let name = format!("`{file}`");
        let row = rows.iter().find(|row| {
            row.first()
                .is_some_and(|first| first.split(',').any(|part| part.trim() == name))
        });
        let Some(row) = row else {
            return Err(format!(
                "CAUSE: data/sources/{file} has no row in the table of data/SOURCES.md. Every snapshot gets a row that starts with `{file}` and gives its origin, date, SHA-256 and licence (REPO.md, Rules)."
            ));
        };
        for (wanted, at) in &columns {
            if row.get(*at).is_none_or(|cell| cell.is_empty()) {
                return Err(format!(
                    "CAUSE: the row for `{file}` in data/SOURCES.md leaves `{wanted}` empty (REPO.md, Rules)."
                ));
            }
        }
    }
    Ok(())
}

/// Directories that hold no source of ours.
const SKIPPED_DIRS: &[&str] = &["target", "build", "node_modules"];

fn walk(dir: &Path, wanted: &dyn Fn(&Path) -> bool, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !name.starts_with('.') && !SKIPPED_DIRS.contains(&name.as_str()) {
                walk(&path, wanted, found);
            }
        } else if wanted(&path) {
            found.push(path);
        }
    }
}

fn shown(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Every crate in the repository: its directory relative to the root, and its manifest text.
/// Found by walking the tree, not from the workspace member list, so a crate added anywhere
/// is checked.
pub fn crate_manifests() -> Vec<(String, String)> {
    let root = root();
    let mut found = Vec::new();
    walk(
        &root,
        &|path| path.file_name().is_some_and(|name| name == "Cargo.toml"),
        &mut found,
    );
    let mut manifests: Vec<(String, String)> = found
        .iter()
        .filter(|path| path.parent() != Some(root.as_path()))
        .map(|path| {
            let dir = shown(path.parent().expect("a manifest has a directory"));
            (dir, fs::read_to_string(path).expect("readable manifest"))
        })
        .collect();
    manifests.sort();
    manifests
}

/// Every `.rs` file under `dir`, with its path relative to the repo root.
pub fn rust_files(dir: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    walk(
        dir,
        &|path| path.extension().is_some_and(|ext| ext == "rs"),
        &mut found,
    );
    let mut files: Vec<(String, String)> = found
        .iter()
        .map(|path| {
            (
                shown(path),
                fs::read_to_string(path).expect("readable source"),
            )
        })
        .collect();
    files.sort();
    files
}
