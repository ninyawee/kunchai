# How this repo is laid out

Read this before you change anything. It says where each idea lives and who may write there.

## One idea, one place, one writer

If your change does not fit a row, stop and ask. Do not make a second place for an idea that has one.

| Idea | The one place | Only writer |
|---|---|---|
| What the system has to be | `docs/spec.md` | Ben, through a pull request |
| Why a decision was made | the pull request's `## Why`. There are no ADR files. | whoever opens it |
| The sound inventory and its 16-bit packing | `crates/core/src/phon.rs` | core |
| The float functions the core needs without the standard library | `crates/core/src/num.rs` | core |
| Thai spelling to sound: IPA, respelling, rules; which characters a word is written with | `crates/core/src/thai.rs`, `crates/core/src/thai/` | core |
| Which Latin spellings mean which sounds, and their costs; what a buffer may hold, tone digits included | `crates/core/src/latin.rs`, `crates/core/src/latin/` | core |
| The lexicon's byte format, reading and writing it | `crates/core/src/lexicon.rs`, `crates/core/src/lexicon/` | core |
| Ranking: paths, costs, weights | `crates/core/src/decode.rs`, `crates/core/src/decode/`, `crates/core/src/engine.rs` | core |
| What the engine remembers of the user's picks | `crates/core/src/memory.rs` | core |
| The seam between ranking and presentation | `crates/core/src/convert.rs` | core |
| What each key does, when a digit is a tone and when it picks a row, which candidates show and in what order (`session::rows`), and the page size | `crates/core/src/session.rs` (`crates/ffi/include/kunchai.h` repeats the page size for C++; a test compares them) | core |
| A stand-in engine for tests that are not about ranking | `crates/core/src/toy.rs` | core |
| Turning upstream files into snapshots, and snapshots into `lexicon.bin`; which source a reading's tones come from | `crates/lexgen/` | data |
| The snapshots themselves | `data/sources/` | data |
| Where each snapshot came from, its date, hash and licence | `data/SOURCES.md` | data |
| The licence of the data and who must be credited | `data/LICENSE`, `data/ATTRIBUTION.md` | data |
| Words, readings and tones written by hand | `data/sources/extra.tsv` | data |
| What a right answer is | `eval/gold.tsv` | Ben, or an agent that has not seen the decoder's output for the case |
| How the evaluation set is laid out and who may change it | `eval/README.md` | Ben, through a pull request |
| The command line | `crates/cli/` | shell |
| The C ABI, including whether a session learns; where the lexicon is looked for; the user's memory file | `crates/ffi/` (the command line reads the lexicon file it is given itself) | shell |
| The fcitx5 addon, its `.conf` files and its tests | `fcitx5/` | shell |
| The Android app: its Gradle build (which runs cargo and `kunchai-lexgen`), the JNI file over the C ABI, the one Kotlin door to it (`Kunchai.kt`), the lexicon's copy on the phone | `android/` (`android/app/build.gradle.kts`, `src/main/cpp/`, `Kunchai.kt`, `Lexicon.kt`) | shell |
| The Android input method service: which field gets what (`Field.kt`), how the editor follows the session and how the editor's own changes are told from the keyboard's (`EditorTracker.kt`), when memory is saved, the hardware keyboard (which key is what on which layout is `SessionKey.hardware` in `Kunchai.kt`, what the service does with it is `SessionKey.route` there, and which key-ups it takes is `TakenKeys`; the layout asked of Android is in `method.xml`; the bar it gets instead of the keys is the keyboard view with its strip alone) | `android/app/src/main/java/org/saacoop/kunchai/KunchaiIme.kt`, `Field.kt`, `EditorTracker.kt`, `Kunchai.kt`, `res/xml/method.xml` | shell |
| The touch keyboard: which key is where (`KeyboardLayout.kt`), every size and colour (`KeyboardStyle.kt`), drawing, touch, the candidate strip, and the strip alone as the bar a hardware keyboard gets (`KeyboardView.kt`) | `android/app/src/main/java/org/saacoop/kunchai/Keyboard*.kt` | shell |
| The setup screen and the app's words in English and Thai | `android/app/src/main/java/org/saacoop/kunchai/MainActivity.kt`, `MarkdownText.kt`, `android/app/src/main/res/values*/strings.xml` | shell |
| The Android tests: JVM unit tests, the bridge and multi-touch test, the keyboard view's insets in a window (`KeyboardInsetsCase.kt`), the setter of a test keyboard's layout (`SetKeyboardLayout.kt`), and the debug-only fields and key dump the typing cases use | `android/app/src/test/`, `android/app/src/androidTest/`, `android/app/src/debug/` | shell |
| Building and testing the Android app on a private emulator | `ops/android-test.sh` | shell |
| Installing on a machine | `ops/` | shell |
| The evaluation gates, the completion measure, the tone measure, and the user examples not met yet | `crates/cli/src/eval.rs` | shell |
| The gates run on the real lexicon, and their ratchets | `crates/cli/tests/gates_real.rs` | shell |
| The repo's rules as tests | `ci/guard/src/lib.rs` | ops |
| The proof that each rule bites | `ci/guard/tests/break_it.rs` | ops |
| The rules run against this repo | `ci/guard/tests/workspace.rs` | ops |
| The pipeline | `.github/workflows/ci.yml` | ops |
| Workspace, toolchain, build profile, ignore rules | `Cargo.toml`, `rust-toolchain.toml`, `mise.toml`, `.gitignore` | ops |
| Why `wt merge` refuses | `.config/wt.toml` | ops |
| What agents read first | `AGENTS.md`, which points here. No `CLAUDE.md`. | ops |
| This map | `REPO.md` | ops |

## Domains

| Domain | Owns | Its check |
|---|---|---|
| core | `crates/core/` | `cargo test -p kunchai-core`, `cargo build -p kunchai-core --lib --target x86_64-unknown-none` (a target with no standard library), and `cargo build -p kunchai-core --target wasm32-unknown-unknown` |
| data | `crates/lexgen/`, `data/` | `cargo test -p kunchai-lexgen`, which builds the lexicon twice and compares the bytes (`tests/build.rs`) |
| shell | `crates/cli/`, `crates/ffi/`, `fcitx5/`, `android/`, `ops/` | `cargo test -p kunchai-cli -p kunchai-ffi`, `ctest --test-dir fcitx5/build`, `./gradlew assembleDebug lint test` in `android/`, and, run by hand before a change lands: `ops/test-install.sh <empty dir>` for `ops/` (CI does not run it: it needs an ordinary user, and the addon job runs as root) and `ops/android-test.sh` for `android/` (CI does not run it: it needs the Android SDK and KVM) |
| ops | the workspace root, `ci/`, `.github/` | `cargo test -p guard` |

## Rules

Each of these is a test in `ci/guard`, proved by a case that breaks it. Where the compiler can hold a rule, it does; where it cannot, the guard keeps a list of what is allowed and refuses the rest; elsewhere it reads text, which a determined spelling can get round (see the end of this section).

- **Only `crates/ffi` may write `unsafe`.** The workspace forbids it; `crates/ffi` keeps its own lint table because a C ABI cannot be written without it. No crate exports a macro (`macro_export`), since a macro from one crate can wrap `unsafe` for another, where the lint does not see it. Every `Cargo.toml` in the tree is checked, with each inline table read key by key (`lib = { proc-macro = true }` is `lib.proc-macro`): each other crate takes the workspace lints, starts no workspace of its own, is no proc-macro and has no build script. A table name may be quoted only in a platform dependency table (`[target.'cfg(unix)'.dependencies]`) and in the root's `[profile.*]`. The root's `members` must be exactly the crates in the tree, with no `exclude`, `[patch]` or `[package]`, and every `path` dependency points at one of them. There is no `.cargo/` config anywhere in the tree and no symbolic link (the walk skips `target/`, `fcitx5/build/`, the Android build's output (`android/.gradle/`, `android/.kotlin/`, `android/build/`, `android/app/build/`, `android/app/.cxx/`), an editor's `.#` lock file, and `.venv/`, `node_modules/` and `__pycache__/` outside a crate; no crate may sit in one).
- **The core depends on nothing and does no I/O.** It is `#![no_std]`, and CI builds its library for `x86_64-unknown-none`, a target with no standard library at all, so nothing in it can reach a filesystem, clock, thread, environment, socket or terminal whatever the text looks like. `crates/core` holds only `Cargo.toml`, `src/` and `tests/` (no `src/main.rs`, `src/bin/`, `examples/`, `benches/` or `build.rs`); its manifest is a short list of allowed keys with no dependency of any kind; its source has no `extern` but `extern crate alloc;` and `#[cfg(test)] extern crate std;` at the top of `lib.rs`, and no `env!` or `option_env!`. A host reads the lexicon and hands it over as bytes. The core also builds for `wasm32-unknown-unknown`, for the browser.
- **No crate compiles a file in.** Every `.rs` under a crate directory outside its `tests/` is read: the include macros, the assembler macros and `#[path]` are refused by name, so the lexicon stays a separate work. A source file the guard cannot read the way rustc does (a shebang line, an unclosed literal) is refused.
- **Every CI job that builds Rust installs the toolchain `rust-toolchain.toml` pins**, by a `dtolnay/rust-toolchain@master` step with that `toolchain:` or a bare `rustup toolchain install`, and nothing picks another. Every file in `.github/workflows/` is read. Each `run:` is read as the shell reads it (quotes, backslashes, comments, redirections), and what it may do comes from lists in `ci/guard/src/lib.rs` that ops owns: `ALLOWED_ACTIONS`, `ALLOWED_CONTAINERS`, `ALLOWED_COMMANDS` (the first word of every command; no script from the repo, and nothing that writes or moves files: output goes only to `/dev/null` or `$GITHUB_STEP_SUMMARY`), `GIT_SUBCOMMANDS`, `CMAKE_OPTIONS` and `CTEST_OPTIONS` (so neither runs a script of its own; cmake does run the CMake files, which go through the line rule, as do the Android app's Gradle scripts, which run cargo) and `ALLOWED_ENV`. A refusal names the list to change. `+toolchain` or a word with `$` after a Rust tool, other `rustup` subcommands, compiler packages, `RUST*`/`CARGO_*` variables off the list and any `GIT_*` variable are refused; a workflow shape the guard does not know is refused. There is no `.github/actions/`, no `rust-toolchain` file and no second `rust-toolchain.toml`. `ci.yml` must still run `cargo test --workspace` with nothing excluded or skipped, the no-std build and the wasm build.
- **Every file in `data/sources/` has a row in the table of `data/SOURCES.md`** with its origin, the date it was fetched, the upstream file's hash and its licence, or says it was written by hand. A downloaded file's row links the upstream file, gives a well-formed date and hash, a licence from `LICENCES` (in `ci/guard/src/lib.rs`, owner ops), and a command that writes that file; a hand-written file's row names only that file. No cell before Command is a placeholder: `?` outside a link, or a cell that is only TODO, TBD, Unknown or N/A. `data/sources/` holds no directories, and `data/` nothing outside its known entries.

What the guard cannot catch: a deliberate, obfuscated attempt to get round it is for review, not for a text check, and a table pasted into source by hand is not something a test can tell from code; do not do it. Nor does it read what an outside crate does: a registry or git dependency (`include_dir!`, `#[derive(RustEmbed)]`) can compile a file in or run code at build time, so a new external dependency is for review, as is what a CMake file runs and what an allowed action does with its inputs.

## Licences

Code is MIT (`LICENSE`). Everything under `data/`, and the `lexicon.bin` built from it, is CC BY-SA 4.0 (`data/LICENSE`), because the pronunciations come from Wiktionary. The two are separate works: the programs load the lexicon as bytes at run time and never compile it in. Do not copy data into a source file, and do not copy code or test cases from GPL projects.

## Landing a change

One agent, one worktree, one branch: `wt switch --create <branch>`. Push the branch and open a pull request into `main` (`gh pr create`). Ben merges. `wt merge` is switched off in `.config/wt.toml`.

CI gates: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` (which holds the guard and the evaluation gates), the release speed test, each crate checked alone, the core built for `x86_64-unknown-none` (no standard library) and for `wasm32-unknown-unknown`, and the addon built and tested. Every step this repo writes prints a `CAUSE:` line naming what broke when it fails.
