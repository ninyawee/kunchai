# kunchai

A phonetic input method for Thai. Type Thai the way it sounds, in Latin letters on a US keyboard, and get Thai script: `kon` gives คน, `wannee` gives วันนี้, `kunmaechop` gives คุณแม่ชอบ. It works like Google Input Tools' Thai mode, but as a real input method: it runs in every application, offline, on Linux with fcitx5. It is built for [Omarchy](https://omarchy.org/) (Arch Linux, Hyprland, Wayland).

![Google Input Tools, the behaviour this copies](Assets/Animation.gif)

## Why

1. Thai keycaps are opaque. English ones let the light through.
2. Many common Thai words are hard to spell without a mistake.
3. Typing is faster on the English layout.

## Install on Omarchy

You need `rustup`, `cmake`, a C++ compiler (`base-devel`) and `fcitx5`, which Omarchy already runs.

```sh
ops/install.sh    # builds, then installs for your user only; no root, no config change
ops/enable.sh     # adds kunchai to your fcitx5 input methods; asks before it changes anything
```

Then switch input method with Super+I, or tap Left Shift. `ops/uninstall.sh` removes everything except what kunchai learned from your picks (`~/.local/share/kunchai/memory.tsv`).

`install.sh` puts the addon in `~/.local/lib/fcitx5/`, two `.conf` files in `~/.local/share/fcitx5/`, and the lexicon in `~/.local/share/kunchai/`. `enable.sh` goes through fcitx5's own D-Bus controller, so fcitx5 writes its profile itself. After installing a newer build over one fcitx5 has loaded, restart fcitx5 with `omarchy-restart-xcompose`.

## Typing

Type letters; the Latin stays underlined while candidates show in a popup.

| Key | What it does |
|---|---|
| Space or Enter | Commit the highlighted candidate. No space or newline is added. |
| 1 to 6 | Commit that candidate. |
| Down, Up, Tab, Shift+Tab | Move the highlight. PageDown and PageUp turn the page. |
| Shift+Enter | Commit the Latin letters as typed. |
| Backspace | Delete the last letter. |
| Escape | Discard what is typed. |
| `'` | Force a syllable break (`pa'ak`). |
| Punctuation | Commit the highlighted candidate, then type the character. |

Spell the way Thai chat romanization goes: no tones, `ee` for อี, `oo` for อู, plain `k p t` for both ก/ค, ป/พ, ต/ท. `r` and `l` may swap and a cluster's second consonant may be dropped (`pai` for ปลาย). Words can run together without spaces.

When the first candidate is wrong, pick the right one. kunchai remembers the pick for those letters and offers it first after one or two picks. Accepting the first candidate teaches it nothing.

The last candidate on the first page is always the Latin as typed. A candidate that covers only the start of what you typed commits that word and keeps the rest.

## How good it is

Measured on 2026-12-18 against 1,270 test cases written without looking at the engine's output (`eval/gold.tsv`):

- Clear cases (`must`): the right text is the first candidate 94.7% of the time, and among the first three 99.7%.
- The examples this project started from: 13 of 17 are first, 15 are in the first three. The four that are not, and why, are in `docs/spec.md` under "Not met yet".
- A 40-letter buffer converts in under 1 ms; the lexicon loads in about 25 ms.

Run it yourself: `cargo run --release -p kunchai-cli -- eval eval/gold.tsv`.

It was tested end to end in an isolated Wayland session (sway) with foot, GTK4 and Qt6 applications. It has not yet been typed with on Hyprland itself, in Chrome or Electron applications, or under X11. Known limits are listed at the end of `docs/spec.md`.

## Try it without installing

```sh
cargo run --release -p kunchai-lexgen -- build          # makes data/lexicon.bin
cargo run --release -p kunchai-cli -- decode kraikinkaikai
cargo run --release -p kunchai-cli -- repl
```

## How it is built

- `crates/core`: everything that decides what you get. Sounds, the lexicon format, the table of Latin spellings, the decoder, the memory, and the key-in, state-out session. It has no dependencies and does no I/O, and it builds for WebAssembly.
- `crates/lexgen`: builds `data/lexicon.bin` from the snapshots in `data/sources/`.
- `crates/ffi` and `fcitx5/`: a C interface over the core, and a one-file fcitx5 addon on top of it.
- `crates/cli`: the `kunchai` command, for trying the decoder and running the evaluation.
- `docs/spec.md` says what the system has to be. `REPO.md` says where each idea lives.

`MVPs/`, `PIME/`, `Research/` and `test.csv` are the earlier Python and Windows experiments, kept as they were.

## Licences

Code is MIT (`LICENSE`).

The data under `data/` and the lexicon built from it are **CC BY-SA 4.0** (`data/LICENSE`), because the pronunciations come from Wiktionary. Word counts come from the Thai National Corpus and VISTEC-TP-TH-2021, more readings from Volubilis. `data/ATTRIBUTION.md` credits every source and `data/SOURCES.md` records where each file came from. The programs load the lexicon as a file at run time and never compile it in, so the code stays MIT.

## Where this departs from the house standard

This project follows `META_SOFTWARE.md`, with these departures:

| Standard | Here | Why |
|---|---|---|
| Desktop shell in GPUI | A C++ fcitx5 addon (`fcitx5/kunchai.cpp`) | An input method has no window of its own. On Linux it has to be a plugin of the input method framework, and fcitx5 loads C++ shared libraries. The file only maps keys and draws what the core's session returns. |
| `unsafe_code = "forbid"` everywhere | `crates/ffi` allows `unsafe` | A C interface cannot be written without it. It is the only crate that may, and a guard test checks that. |
| `crates/store` with PostgreSQL | No store crate | There is no database. The lexicon is one read-only file and the memory is one small text file, both read and written by `crates/ffi`. |
| `crates/desktop`, `crates/wasm`, `web/` | None yet | No desktop window or web page is in scope. The core does build for `wasm32-unknown-unknown`, and CI checks it, so a web front end can be added. |
| GitLab merge requests (`glab`) | GitHub pull requests (`gh`) and GitHub Actions | The repository lives on GitHub. |
| Anneal on the core | Not used | Not set up for this project yet. |
