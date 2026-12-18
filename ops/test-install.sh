#!/usr/bin/env bash
# Checks ops/install.sh and ops/uninstall.sh against a fake home, from a read-only copy of
# the checkout. Never touches the real home: HOME, XDG_* and PREFIX_HOME all point into
# <scratch>, which must not exist yet or be empty.
#
#   ops/test-install.sh <scratch>
#
# Checks: the build happens under --build-dir with the checkout read-only; a stale
# data/lexicon.bin is not installed (the lexicon is built again); a home path with & and a
# space gives a correct Library= line; --skip-lexicon keeps a lexicon in place and says so;
# uninstall leaves only memory.tsv.
set -euo pipefail

if [[ $# -ne 1 ]]; then
    echo "usage: ops/test-install.sh <scratch dir>" >&2
    exit 2
fi
if [[ $EUID -eq 0 ]]; then
    echo "test-install.sh: run it as an ordinary user; a read-only checkout does not stop root" >&2
    exit 2
fi
repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
mkdir -p "$1"
scratch=$(cd "$1" && pwd)
if [[ -n $(ls -A "$scratch") ]]; then
    echo "test-install.sh: $scratch is not empty" >&2
    exit 2
fi

fail() { echo "FAIL: $*" >&2; exit 1; }

# A read-only copy of the tracked files, with a stale lexicon in it.
checkout=$scratch/checkout
mkdir -p "$checkout"
(
    cd "$repo"
    git ls-files -z | while IFS= read -r -d '' file; do
        [[ -f $file ]] && printf '%s\0' "$file"
    done | xargs -0 cp --parents -t "$checkout"
)
mkdir -p "$checkout/data"
echo stale >"$checkout/data/lexicon.bin"
chmod -R a-w "$checkout"
trap 'chmod -R u+w "$checkout"' EXIT

# The toolchain rust-toolchain.toml pins, found now: under the fake home, rustup would not
# find its own configuration. Tools run through mise shims keep the real mise configuration
# (read only); mise's cache and state go to the scratch directory.
cargo_path=$(cd "$repo" && rustup which cargo)
toolchain=$(dirname "$cargo_path")
real_home=$HOME

fake_home="$scratch/home r&d"
mkdir -p "$fake_home" "$scratch/tmp"
run() {
    env -u DBUS_SESSION_BUS_ADDRESS -u WAYLAND_DISPLAY -u DISPLAY \
        XDG_RUNTIME_DIR="$scratch/run" XDG_DATA_DIRS="$scratch/none" \
        XDG_CONFIG_DIRS="$scratch/none" \
        HOME="$fake_home" XDG_DATA_HOME="$fake_home/.local/share" \
        XDG_CONFIG_HOME="$fake_home/.config" XDG_CACHE_HOME="$fake_home/.cache" \
        XDG_STATE_HOME="$fake_home/.local/state" TMPDIR="$scratch/tmp" \
        CARGO_HOME="${CARGO_HOME:-$real_home/.cargo}" \
        MISE_DATA_DIR="${MISE_DATA_DIR:-$real_home/.local/share/mise}" \
        MISE_CONFIG_DIR="${MISE_CONFIG_DIR:-$real_home/.config/mise}" \
        MISE_CACHE_DIR="$scratch/mise-cache" MISE_STATE_DIR="$scratch/mise-state" \
        PATH="$toolchain:$PATH" PREFIX_HOME="$fake_home" "$@"
}

echo "== an empty --build-dir is refused, in both spellings"
for args in "--build-dir=" "--build-dir|"; do
    IFS='|' read -r -a argv <<<"$args"
    [[ $args == *'|' ]] && argv+=("")
    status=0
    run "$checkout/ops/install.sh" "${argv[@]}" >"$scratch/empty.log" 2>&1 || status=$?
    [[ $status -eq 2 ]] || fail "install.sh with an empty --build-dir ($args) exited $status, not 2"
    grep -q "needs a directory" "$scratch/empty.log" || fail "no message for an empty --build-dir"
done

echo "== install"
run "$checkout/ops/install.sh" --build-dir "$scratch/build" >"$scratch/install.log" 2>&1 ||
    fail "install.sh failed; see $scratch/install.log"

conf=$fake_home/.local/share/fcitx5/addon/kunchai.conf
want="Library=$fake_home/.local/lib/fcitx5/libkunchai"
grep -qxF "$want" "$conf" || fail "Library= line is wrong: $(grep Library= "$conf")"
lexicon=$fake_home/.local/share/kunchai/lexicon.bin
[[ $(head -c 6 "$lexicon") != stale ]] || fail "the stale lexicon was installed"
cmp -s "$lexicon" "$scratch/build/lexicon.bin" || fail "the installed lexicon is not the one built"
for file in .local/lib/fcitx5/libkunchai.so .local/share/fcitx5/inputmethod/kunchai.conf \
    .local/share/kunchai/LICENSE .local/share/kunchai/ATTRIBUTION.md; do
    [[ -f $fake_home/$file ]] || fail "$file was not installed"
done

echo "== --skip-lexicon keeps the lexicon in place and says it may be of another format"
cp "$lexicon" "$scratch/lexicon-before.bin"
run "$checkout/ops/install.sh" --build-dir "$scratch/build" --skip-lexicon \
    >"$scratch/install-skip.log" 2>&1 || fail "install.sh --skip-lexicon failed; see $scratch/install-skip.log"
cmp -s "$lexicon" "$scratch/lexicon-before.bin" || fail "--skip-lexicon changed the installed lexicon"
grep -q "is kept as it is" "$scratch/install-skip.log" ||
    fail "--skip-lexicon did not say that the lexicon in place is kept"
! grep -q "no lexicon installed" "$scratch/install-skip.log" ||
    fail "--skip-lexicon said no lexicon is installed, though one is"

echo "== uninstall"
echo "kon	คน	2	0" >"$fake_home/.local/share/kunchai/memory.tsv"
run "$checkout/ops/uninstall.sh" >"$scratch/uninstall.log" 2>&1 || fail "uninstall.sh failed"
left=$(cd "$fake_home" && find . -type f | sort)
[[ $left == "./.local/share/kunchai/memory.tsv" ]] || fail "uninstall left: $left"
run "$checkout/ops/uninstall.sh" >>"$scratch/uninstall.log" 2>&1 || fail "a second uninstall failed"

echo "== passed"
