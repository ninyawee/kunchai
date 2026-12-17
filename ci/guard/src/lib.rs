//! The repo's rules as functions over file text, so each can be run on the real tree
//! (`tests/workspace.rs`) and on a case built to break it (`tests/break_it.rs`).
//!
//! A refusal is a `CAUSE:` line that names what broke and where the rule is written.
//! Every rule fails closed: text it cannot read as the plain form it expects is refused.
//!
//! The strongest rule is not here but in the compiler: `crates/core` is `#![no_std]`, so it
//! has no file, clock, thread, socket or terminal to reach for. The checks on the core below
//! keep that attribute in place and close the ways round it.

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

/// A multi-line TOML string can hold lines that look like tables, so no manifest may have one.
fn multi_line_string(manifest: &str) -> Option<usize> {
    manifest
        .lines()
        .position(|line| line.contains("\"\"\"") || line.contains("'''"))
        .map(|at| at + 1)
}

/// Rule: the workspace forbids `unsafe`.
pub fn check_workspace_forbids_unsafe(root_manifest: &str) -> Result<(), String> {
    if let Some(line) = multi_line_string(root_manifest) {
        return Err(format!(
            "CAUSE: Cargo.toml:{line} has a multi-line string, which can hide a table from the guard. Write it on one line (REPO.md, Rules)."
        ));
    }
    let forbids = section(root_manifest, "workspace.lints.rust")
        .iter()
        .any(|line| line.replace(' ', "") == "unsafe_code=\"forbid\"");
    if forbids {
        Ok(())
    } else {
        Err("CAUSE: the workspace Cargo.toml no longer sets `unsafe_code = \"forbid\"` under [workspace.lints.rust] (REPO.md, Rules).".to_string())
    }
}

/// Rule: every crate takes the workspace lints, except `crates/ffi`, which must not pretend to.
/// `member` is the crate's directory relative to the repo root.
pub fn check_lints(member: &str, manifest: &str) -> Result<(), String> {
    if let Some(line) = multi_line_string(manifest) {
        return Err(format!(
            "CAUSE: {member}/Cargo.toml:{line} has a multi-line string, which can hide a table from the guard. Write it on one line (REPO.md, Rules)."
        ));
    }
    let own_workspace = manifest
        .lines()
        .map(|line| without_toml_comment(line).replace(' ', ""))
        .any(|line| line.starts_with("[workspace") || line.starts_with("workspace."));
    if own_workspace {
        return Err(format!(
            "CAUSE: {member}/Cargo.toml starts a workspace of its own, which takes it out from under the workspace lints. There is one workspace, at the root (REPO.md, Rules)."
        ));
    }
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

/// Words that let a cargo config file switch lints off or swap the compiler.
const COMPILER_OVERRIDES: &[&str] = &["rustflags", "cap-lints", "rustc", "lints"];

/// Rule: no cargo config file changes how the compiler is run, since `--cap-lints allow`
/// there would switch off `unsafe_code = "forbid"` without touching a manifest.
pub fn check_cargo_config(file: &str, text: &str) -> Result<(), String> {
    for (number, line) in text.lines().enumerate() {
        let code = without_toml_comment(line).to_lowercase();
        if let Some(word) = COMPILER_OVERRIDES.iter().find(|word| code.contains(**word)) {
            return Err(format!(
                "CAUSE: {file}:{} sets `{word}`, which can switch off the workspace lints or swap the compiler (REPO.md, Rules).",
                number + 1
            ));
        }
    }
    Ok(())
}

/// The only keys the core's `[package]` table may hold. Anything else could be a dependency,
/// a build script or another library path, however it is spelled.
pub const CORE_MANIFEST_KEYS: &[&str] = &[
    "name",
    "version",
    "description",
    "edition.workspace",
    "rust-version.workspace",
    "license.workspace",
    "publish.workspace",
];

/// Rule: the core crate depends on nothing, dev-dependencies included, and has no build
/// script. Its manifest is a `[package]` table of the keys above and `[lints]` taking the
/// workspace's; every other line is refused.
pub fn check_core_manifest(manifest: &str) -> Result<(), String> {
    let refuse = |number: usize, line: &str, why: &str| {
        Err(format!(
            "CAUSE: {CORE_CRATE}/Cargo.toml:{} {why} (`{}`). The core depends on nothing, dev-dependencies included, and has no build script; its manifest holds only its name and the workspace's settings (REPO.md, Rules).",
            number + 1,
            line.trim()
        ))
    };
    let mut table = "";
    for (number, line) in manifest.lines().enumerate() {
        let code = without_toml_comment(line).trim();
        if code.is_empty() {
            continue;
        }
        if code.contains("\"\"\"") || code.contains("'''") || code.contains('\\') {
            return refuse(
                number,
                code,
                "has a multi-line string or a backslash, which can hide a line",
            );
        }
        if code == "[package]" || code == "[lints]" {
            table = code;
            continue;
        }
        if code.starts_with('[') {
            return refuse(number, code, "opens a table the core may not have");
        }
        let Some((key, value)) = code.split_once('=') else {
            return refuse(number, code, "is not `key = value`");
        };
        let (key, value) = (key.trim(), value.trim());
        let allowed = match table {
            "[package]" => CORE_MANIFEST_KEYS.contains(&key) && !value.starts_with(['{', '[']),
            "[lints]" => key == "workspace" && value == "true",
            _ => false,
        };
        if !allowed {
            return refuse(number, code, "sets a key the core may not have");
        }
    }
    Ok(())
}

/// Rule: the core has no build script, which would run on the build machine with every
/// right the builder has. `files` are paths relative to the core crate.
pub fn check_core_files(files: &[String]) -> Result<(), String> {
    match files.iter().find(|file| file.ends_with("build.rs")) {
        Some(file) => Err(format!(
            "CAUSE: {CORE_CRATE}/{file} is a build script. The core is plain source with nothing run at build time (REPO.md, Rules)."
        )),
        None => Ok(()),
    }
}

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
        } else if c == 'r' && starts_raw_string(&chars, i) {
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
    out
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

/// Rule: the core is built without the standard library. `lib_rs` must open, after its doc
/// comment, with `#![no_std]`, unconditionally.
pub fn check_core_is_no_std(lib_rs: &str) -> Result<(), String> {
    let tokens = tokens(&code_only(lib_rs));
    if sequence_at(&tokens, 0, &["#", "!", "[", "no_std", "]"]) {
        Ok(())
    } else {
        Err(format!(
            "CAUSE: {CORE_CRATE}/src/lib.rs does not open with `#![no_std]`. Without the standard library the core has no file, clock, thread or socket to use, which is what keeps it free of I/O and building for wasm32-unknown-unknown (REPO.md, Rules)."
        ))
    }
}

/// Names that read a file or the environment into the program at build time. They are
/// refused wherever they appear, so a renamed import does not get through.
pub const BUILD_TIME_READS: &[&str] = &["include_bytes", "include_str", "option_env"];

/// The first use, in blanked tokens, of a macro that reads a file or the environment at
/// build time.
fn build_time_read(tokens: &[(usize, String)]) -> Option<(usize, String)> {
    let text = |at: usize| tokens.get(at).map(|(_, word)| word.as_str());
    tokens.iter().enumerate().find_map(|(at, (line, word))| {
        let named = BUILD_TIME_READS.contains(&word.as_str());
        // `include` and `env` are ordinary words too, so only the macro call and the path
        // into the standard library count.
        let called = matches!(word.as_str(), "include" | "env")
            && ((text(at + 1) == Some("!")
                && matches!(text(at + 2), Some("(") | Some("[") | Some("{")))
                || (at >= 2
                    && text(at - 1) == Some("::")
                    && matches!(text(at - 2), Some("core" | "std"))));
        (named || called).then(|| (*line, word.clone()))
    })
}

/// Rule: the core's source cannot leave the core. `extern` is refused but for the two lines
/// `lib.rs` needs (`extern crate alloc;` and, for tests only, `extern crate std;`), a `#[path]`
/// attribute is refused because it can pull in a file the guard does not read, and so are the
/// macros that read a file or the environment at build time. Comments and string contents are
/// not looked at.
pub fn check_core_source(file: &str, source: &str) -> Result<(), String> {
    let tokens = tokens(&code_only(source));
    let refuse = |line: usize, what: String| {
        Err(format!(
            "CAUSE: {file}:{line} {what}. The core is `no_std` and self-contained; the host does I/O and passes the result in (REPO.md, Rules)."
        ))
    };
    let is_lib = file.ends_with("src/lib.rs");
    for (at, (line, word)) in tokens.iter().enumerate() {
        match word.as_str() {
            "extern" => {
                let alloc = sequence_at(&tokens, at, &["extern", "crate", "alloc", ";"]);
                let test_std = sequence_at(&tokens, at, &["extern", "crate", "std", ";"])
                    && at >= 7
                    && sequence_at(&tokens, at - 7, &["#", "[", "cfg", "(", "test", ")", "]"]);
                if !(is_lib && (alloc || test_std)) {
                    return refuse(
                        *line,
                        "uses `extern`, which can bring in the standard library, another crate or a C function; only `extern crate alloc;` and `#[cfg(test)] extern crate std;` in lib.rs are allowed".to_string(),
                    );
                }
            }
            "path" if at >= 2 && sequence_at(&tokens, at - 2, &["#", "["]) => {
                return refuse(
                    *line,
                    "uses `#[path]`, which can pull in a file from outside the crate".to_string(),
                );
            }
            _ => {}
        }
    }
    if let Some((line, name)) = build_time_read(&tokens) {
        return refuse(
            line,
            format!("uses `{name}`, which reads a file or the environment at build time"),
        );
    }
    Ok(())
}

/// Rule: no crate compiles a file in, so the lexicon stays a separate work loaded at run
/// time. Applies to every crate's `src/` and build script. It catches the include macros
/// under any name; it cannot catch data pasted into source by hand.
pub fn check_no_file_compiled_in(file: &str, source: &str) -> Result<(), String> {
    match build_time_read(&tokens(&code_only(source))) {
        Some((line, name)) if name != "option_env" && name != "env" => Err(format!(
            "CAUSE: {file}:{line} uses `{name}`. The lexicon and other data are loaded as bytes at run time and never compiled in (REPO.md, Licences)."
        )),
        _ => Ok(()),
    }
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

/// Ways a workflow can pick a toolchain other than the pinned one, or change how it runs.
const TOOLCHAIN_OVERRIDES: &[&str] = &[
    "rustup default",
    "rustup override",
    "rustup update",
    "rustup install",
    "rustup run",
    "rustup toolchain add",
    "rustup toolchain link",
    "RUSTUP_TOOLCHAIN",
    "RUSTC",
    "RUSTFLAGS",
    "cap-lints",
];

/// Package managers, and the packages that would bring a compiler of their own.
const PACKAGE_TOOLS: &[&str] = &["pacman", "apt", "apt-get", "dnf", "yum", "apk", "brew"];
const COMPILER_PACKAGES: &[&str] = &["rust", "rustc", "cargo"];

/// Every value given to a `toolchain` key on a line, in block or flow style, quoted or not.
fn toolchain_values(code: &str) -> Vec<String> {
    let mut values = Vec::new();
    for (at, _) in code.match_indices("toolchain") {
        let before = code[..at].chars().next_back();
        if before.is_some_and(|c| is_ident_char(c) || c == '-' || c == '/') {
            continue;
        }
        let rest = code[at + "toolchain".len()..].trim_start_matches(['"', '\'']);
        let Some(value) = rest.trim_start().strip_prefix(':') else {
            continue;
        };
        let value: String = value
            .trim_start()
            .chars()
            .take_while(|c| !c.is_whitespace() && !matches!(c, ',' | '}' | ']'))
            .collect();
        values.push(unquoted(&value).to_string());
    }
    values
}

/// What is wrong with one line of the workflow, if anything.
fn toolchain_offence(code: &str, channel: &str) -> Option<String> {
    if let Some(value) = toolchain_values(code)
        .iter()
        .find(|value| *value != channel)
    {
        return Some(format!("installs Rust `{value}`"));
    }
    if let Some((_, action)) = code.split_once("uses:") {
        let action = unquoted(action).to_lowercase();
        let named = action.contains("toolchain") || action.contains("rust");
        if named && action != "dtolnay/rust-toolchain@master" {
            return Some(format!(
                "uses the action `{action}`, which picks its own toolchain; use dtolnay/rust-toolchain@master with `toolchain: \"{channel}\"`"
            ));
        }
    }
    // A bare `rustup toolchain install` installs what rust-toolchain.toml pins; one with an
    // argument installs something else.
    let names_a_toolchain = code.split("rustup toolchain install").skip(1).any(|rest| {
        let rest = rest.trim_start();
        !rest.is_empty() && !rest.starts_with(['|', '&', ';'])
    });
    if names_a_toolchain {
        return Some("has `rustup toolchain install <name>`".to_string());
    }
    if let Some(found) = TOOLCHAIN_OVERRIDES
        .iter()
        .find(|text| code.contains(**text))
    {
        return Some(format!("has `{found}`"));
    }
    let words: Vec<&str> = code
        .split_whitespace()
        .map(|word| word.trim_matches(['"', '\'']))
        .collect();
    if let Some(word) = words.iter().find(|word| {
        let mut chars = word.chars();
        chars.next() == Some('+') && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
    }) {
        return Some(format!(
            "has `{word}`, a toolchain picked on the command line"
        ));
    }
    let installs = words.iter().any(|word| PACKAGE_TOOLS.contains(word));
    if let Some(package) = words.iter().find(|word| COMPILER_PACKAGES.contains(word))
        && installs
    {
        return Some(format!(
            "installs the package `{package}`, a compiler of its own"
        ));
    }
    None
}

/// The jobs of a workflow: each name with its lines (number from 1, comment removed).
fn workflow_jobs(workflow: &str) -> Vec<(String, Vec<(usize, &str)>)> {
    let mut jobs: Vec<(String, Vec<(usize, &str)>)> = Vec::new();
    let mut in_jobs = false;
    for (number, line) in workflow.lines().enumerate() {
        let code = without_yaml_comment(line).trim_end();
        if code.trim().is_empty() {
            continue;
        }
        let indent = code.len() - code.trim_start().len();
        if indent == 0 {
            in_jobs = code.trim() == "jobs:";
        } else if in_jobs && indent == 2 && code.ends_with(':') {
            jobs.push((code.trim().trim_end_matches(':').to_string(), Vec::new()));
        } else if in_jobs && let Some((_, lines)) = jobs.last_mut() {
            lines.push((number + 1, code));
        }
    }
    jobs
}

/// Rule: every CI job installs the toolchain the repo pins, and nothing in the workflow
/// picks another.
pub fn check_ci_toolchain(toolchain: &str, workflow: &str) -> Result<(), String> {
    let channel = toolchain_channel(toolchain)
        .ok_or("CAUSE: rust-toolchain.toml has no `channel` under `[toolchain]`.".to_string())?;
    for (number, line) in workflow.lines().enumerate() {
        if let Some(offence) = toolchain_offence(without_yaml_comment(line), &channel) {
            return Err(format!(
                "CAUSE: .github/workflows/ci.yml:{} {offence}, but rust-toolchain.toml pins {channel} and every job must use exactly that (REPO.md, Rules).",
                number + 1
            ));
        }
    }
    let jobs = workflow_jobs(workflow);
    if jobs.is_empty() {
        return Err(
            "CAUSE: .github/workflows/ci.yml has no job the guard can read under `jobs:`."
                .to_string(),
        );
    }
    for (name, lines) in &jobs {
        let pinned = lines.iter().any(|(_, code)| {
            toolchain_values(code).contains(&channel) || code.contains("rustup toolchain install")
        });
        if !pinned {
            return Err(format!(
                "CAUSE: the job `{name}` in .github/workflows/ci.yml does not install Rust {channel}. Each job needs `toolchain: \"{channel}\"` or a bare `rustup toolchain install`, which reads rust-toolchain.toml (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

fn cells(row: &str) -> Vec<&str> {
    row.trim()
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}

fn has_date(cell: &str) -> bool {
    cell.as_bytes().windows(10).any(|window| {
        window.iter().enumerate().all(|(at, byte)| match at {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        })
    })
}

fn has_sha256(cell: &str) -> bool {
    cell.split(|c: char| !c.is_ascii_hexdigit())
        .any(|run| run.len() == 64)
}

/// Rule: every data snapshot has a row in the table of data/SOURCES.md that says where it
/// came from. A row for a downloaded file gives a URL, the day it was fetched, the upstream
/// file's SHA-256 and a licence; a row for a file written by hand says so and gives a licence.
/// A mention in prose, or a row of placeholders, does not count.
pub fn check_sources_recorded(files: &[String], sources_md: &str) -> Result<(), String> {
    let lines: Vec<&str> = sources_md.lines().collect();
    let is_row = |line: &str| line.trim_start().starts_with('|');
    let header_at = lines
        .iter()
        .position(|line| is_row(line) && cells(line).first() == Some(&"File"))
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
    let (origin, downloaded, sha, licence) = (
        column("Origin")?,
        column("Downloaded")?,
        column("SHA-256")?,
        column("Licence")?,
    );
    // Only the rows of that table: they end at the first line that is not a row.
    let rows: Vec<Vec<&str>> = lines[header_at + 1..]
        .iter()
        .take_while(|line| is_row(line))
        .map(|line| cells(line))
        .collect();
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
        let cell = |at: usize| row.get(at).copied().unwrap_or("");
        let by_hand = cell(origin).starts_with("Written by hand");
        let names_a_licence =
            cell(licence).chars().any(|c| c.is_ascii_uppercase()) && cell(licence) != "TBD";
        let problem = if !by_hand && !cell(origin).contains("http") {
            Some("Origin gives neither a URL nor `Written by hand`")
        } else if !by_hand && !has_date(cell(downloaded)) {
            Some("Downloaded has no date written as YYYY-MM-DD")
        } else if !by_hand && !has_sha256(cell(sha)) {
            Some("SHA-256 has no 64-digit hash of the upstream file")
        } else if !names_a_licence {
            Some("Licence does not name a licence")
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err(format!(
                "CAUSE: the row for `{file}` in data/SOURCES.md is not filled in: {problem} (REPO.md, Rules)."
            ));
        }
    }
    Ok(())
}

/// Directories, relative to the root, that hold build output and no source of ours.
const SKIPPED: &[&str] = &["target", "fcitx5/build", ".git"];

fn walk(dir: &Path, wanted: &dyn Fn(&Path) -> bool, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !SKIPPED.contains(&shown(&path).as_str()) {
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

fn read_all(found: Vec<PathBuf>) -> Vec<(String, String)> {
    let mut files: Vec<(String, String)> = found
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).expect("readable text");
            (shown(path), text)
        })
        .collect();
    files.sort();
    files
}

/// Every crate in the repository: its directory relative to the root, and its manifest text.
/// Found by walking the whole tree, not from the workspace member list, so a crate added
/// anywhere is checked.
pub fn crate_manifests() -> Vec<(String, String)> {
    let root = root();
    let mut found = Vec::new();
    walk(
        &root,
        &|path| path.file_name().is_some_and(|name| name == "Cargo.toml"),
        &mut found,
    );
    found.retain(|path| path.parent() != Some(root.as_path()));
    read_all(found)
        .into_iter()
        .map(|(file, text)| (file.trim_end_matches("/Cargo.toml").to_string(), text))
        .collect()
}

/// Every cargo config file in the tree (`.cargo/config` or `.cargo/config.toml`).
pub fn cargo_configs() -> Vec<(String, String)> {
    let mut found = Vec::new();
    walk(
        &root(),
        &|path| {
            let in_cargo_dir = path
                .parent()
                .and_then(Path::file_name)
                .is_some_and(|dir| dir == ".cargo");
            let is_config = path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with("config"));
            in_cargo_dir && is_config
        },
        &mut found,
    );
    read_all(found)
}

/// Every `.rs` file under `dir`, with its path relative to the repo root.
pub fn rust_files(dir: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    walk(
        dir,
        &|path| path.extension().is_some_and(|ext| ext == "rs"),
        &mut found,
    );
    read_all(found)
}
