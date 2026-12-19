# For agents

Read `REPO.md` first. It says where each idea lives and who may write there.

Then open the files in the row your change belongs to. Do not read the whole repo.

What the system has to be is in `docs/spec.md`.

The Android APK and Linux fcitx5 addon share the Rust core and lexicon. Keep decoding rules in `crates/core` and verify changes against both platforms. See [README.md](README.md) for build and test commands.
