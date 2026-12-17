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
| Which Latin spellings mean which sounds, and their costs | `crates/core/src/latin.rs`, `crates/core/src/latin/` | core |
| The lexicon's byte format, reading and writing it | `crates/core/src/lexicon.rs`, `crates/core/src/lexicon/` | core |
| Ranking: paths, costs, weights | `crates/core/src/decode.rs`, `crates/core/src/decode/`, `crates/core/src/engine.rs` | core |
| What the engine remembers of the user's picks | `crates/core/src/memory.rs` | core |
| The seam between ranking and presentation | `crates/core/src/convert.rs` | core |
| What each key does, which candidates show, and the page size | `crates/core/src/session.rs` (`crates/ffi/include/kunchai.h` repeats the page size for C++; a test compares them) | core |
| A stand-in engine for tests that are not about ranking | `crates/core/src/toy.rs` | core |
| Turning upstream files into snapshots, and snapshots into `lexicon.bin` | `crates/lexgen/` | data |
| The snapshots themselves | `data/sources/` | data |
| Where each snapshot came from, its date, hash and licence | `data/SOURCES.md` | data |
| The licence of the data and who must be credited | `data/LICENSE`, `data/ATTRIBUTION.md` | data |
| Words and readings written by hand | `data/sources/extra.tsv` | data |
| What a right answer is | `eval/gold.tsv` | Ben, or an agent that has not seen the decoder's output for the case |
| How the evaluation set is laid out and who may change it | `eval/README.md` | Ben, through a pull request |
| The command line | `crates/cli/` | shell |
| The C ABI; where the lexicon is looked for; the user's memory file | `crates/ffi/` (the command line reads the lexicon file it is given itself) | shell |
| The fcitx5 addon, its `.conf` files and its tests | `fcitx5/` | shell |
| Installing on a machine | `ops/` | shell |
| The evaluation gates and the user examples not met yet | `crates/cli/src/eval.rs` | shell |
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
| core | `crates/core/` | `cargo test -p kunchai-core`, and `cargo build -p kunchai-core --target wasm32-unknown-unknown` |
| data | `crates/lexgen/`, `data/` | `cargo test -p kunchai-lexgen`, which builds the lexicon twice and compares the bytes (`tests/build.rs`) |
| shell | `crates/cli/`, `crates/ffi/`, `fcitx5/`, `ops/` | `cargo test -p kunchai-cli -p kunchai-ffi`, `ctest --test-dir fcitx5/build`, and, run by hand before a change to `ops/` lands, `ops/test-install.sh <empty dir>` (CI does not run it: it needs an ordinary user, and the addon job runs as root) |
| ops | the workspace root, `ci/`, `.github/` | `cargo test -p guard` |

## Rules

Each of these is a test in `ci/guard`, proved by a case that breaks it.

- **Only `crates/ffi` may write `unsafe`.** The workspace forbids it; `crates/ffi` keeps its own lint table because a C ABI cannot be written without it. Every `Cargo.toml` in the tree is checked, wherever it sits, and no cargo config file may change compiler flags.
- **The core depends on nothing and does no I/O.** It is `#![no_std]`, so the compiler gives it no filesystem, clock, thread, environment, socket or terminal. The guard keeps that attribute in place, keeps the manifest bare (no dependency of any kind, no build script), and refuses `extern`, `#[path]` and the macros that read a file at build time. A host reads the lexicon and hands it over as bytes. This is what keeps the core building for the browser.
- **No crate compiles a file in.** The include macros are refused in every crate's source, so the lexicon stays a separate work. (A table pasted into source by hand is not something a test can catch; do not do it.)
- **Every CI job installs the toolchain `rust-toolchain.toml` pins**, and nothing in the workflow picks another.
- **Every file in `data/sources/` has a row in the table of `data/SOURCES.md`** with its origin, the date it was fetched, the upstream file's hash and its licence.

## Licences

Code is MIT (`LICENSE`). Everything under `data/`, and the `lexicon.bin` built from it, is CC BY-SA 4.0 (`data/LICENSE`), because the pronunciations come from Wiktionary. The two are separate works: the programs load the lexicon as bytes at run time and never compile it in. Do not copy data into a source file, and do not copy code or test cases from GPL projects.

## Landing a change

One agent, one worktree, one branch: `wt switch --create <branch>`. Push the branch and open a pull request into `main` (`gh pr create`). Ben merges. `wt merge` is switched off in `.config/wt.toml`.

CI gates: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` (which holds the guard and the evaluation gates), the release speed test, each crate checked alone, the core built for `wasm32-unknown-unknown`, and the addon built and tested. Every step this repo writes prints a `CAUSE:` line naming what broke when it fails.
