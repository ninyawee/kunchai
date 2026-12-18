#!/usr/bin/env bash
# Installs kunchai for the current user. Needs no root and touches no fcitx5 configuration.
#
#   ops/install.sh [--build-dir <dir>] [--skip-lexicon]
#
# Builds the release addon and the lexicon, then puts:
#   libkunchai.so                       in ~/.local/lib/fcitx5/
#   addon/kunchai.conf                  in ~/.local/share/fcitx5/  (Library= absolute, no .so)
#   inputmethod/kunchai.conf            in ~/.local/share/fcitx5/
#   lexicon.bin, LICENSE, ATTRIBUTION.md in ~/.local/share/kunchai/
#
# The lexicon is always built again from data/sources (the build is deterministic and takes
# seconds), so a stale data/lexicon.bin is never installed.
#
# --build-dir puts every build product (cmake's tree, cargo's target directory, the lexicon)
#   under <dir>, so the checkout is only read. Without it they go where a developer build
#   puts them: fcitx5/build, target/ and data/lexicon.bin in the repository.
# --skip-lexicon installs without a lexicon: one already installed is kept, whatever its
#   format; without one, kunchai offers only the typed Latin.
# PREFIX_HOME replaces $HOME as the root of the install, for testing against a fake home.
# Making fcitx5 see the addon and adding it to the input method group is ops/enable.sh.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
home=${PREFIX_HOME:-$HOME}
skip_lexicon=false
build_dir=

while [[ $# -gt 0 ]]; do
    case $1 in
        --skip-lexicon) skip_lexicon=true ;;
        --build-dir | --build-dir=*)
            if [[ $1 == --build-dir ]]; then
                build_dir=${2-}
                [[ $# -lt 2 ]] || shift
            else
                build_dir=${1#--build-dir=}
            fi
            # An empty value (often an unset variable) must not mean "build in the checkout".
            if [[ -z $build_dir ]]; then
                echo "install.sh: --build-dir needs a directory" >&2
                exit 2
            fi
            ;;
        *) echo "install.sh: unknown argument '$1'" >&2; exit 2 ;;
    esac
    shift
done

if [[ -n $build_dir ]]; then
    mkdir -p "$build_dir"
    build_dir=$(cd "$build_dir" && pwd)
    cmake_build=$build_dir/fcitx5
    cargo_target=$build_dir/target
    lexicon=$build_dir/lexicon.bin
else
    cmake_build=$repo/fcitx5/build
    cargo_target=$repo/target
    lexicon=$repo/data/lexicon.bin
fi

lib_dir=$home/.local/lib/fcitx5
fcitx_dir=$home/.local/share/fcitx5
data_dir=$home/.local/share/kunchai

# Copies $1 to $2 through a temporary file in the same directory, so a running fcitx5 that
# has the old library mapped keeps its file and the new one appears whole.
place() {
    local from=$1 to=$2 mode=$3 temp
    mkdir -p "$(dirname "$to")"
    temp=$(mktemp "$to.XXXXXX")
    cp "$from" "$temp"
    chmod "$mode" "$temp"
    mv -f "$temp" "$to"
}

echo "== building the addon"
cmake -S "$repo/fcitx5" -B "$cmake_build" -DCMAKE_BUILD_TYPE=Release \
    -DKUNCHAI_CARGO_TARGET_DIR="$cargo_target"
cmake --build "$cmake_build"

if ! $skip_lexicon; then
    echo "== building the lexicon"
    (cd "$repo" && cargo run --release --locked --target-dir "$cargo_target" \
        -p kunchai-lexgen -- build --out "$lexicon")
    if [[ ! -s $lexicon ]]; then
        echo "install.sh: the lexicon build did not produce $lexicon" >&2
        exit 1
    fi
fi

version=$(sed -n 's/^project(kunchai VERSION \([0-9.]*\).*/\1/p' "$repo/fcitx5/CMakeLists.txt")
if [[ -z $version ]]; then
    echo "install.sh: cannot read the version from fcitx5/CMakeLists.txt" >&2
    exit 1
fi

echo "== installing into $home"
place "$cmake_build/bin/libkunchai.so" "$lib_dir/libkunchai.so" 0755

# The replacements are quoted: bash 5.2 and later read an unquoted & in them as the
# matched text, which would corrupt a path such as /home/r&d.
library="$lib_dir/libkunchai"
conf=$(<"$repo/fcitx5/addon/kunchai.conf.in")
conf=${conf//@KUNCHAI_LIBRARY@/"$library"}
conf=${conf//@KUNCHAI_VERSION@/"$version"}
mkdir -p "$fcitx_dir/addon"
generated=$(mktemp "$fcitx_dir/addon/.kunchai.conf.XXXXXX")
trap 'rm -f "$generated"' EXIT
printf '%s\n' "$conf" >"$generated"
place "$generated" "$fcitx_dir/addon/kunchai.conf" 0644
place "$repo/fcitx5/inputmethod/kunchai.conf" "$fcitx_dir/inputmethod/kunchai.conf" 0644

if ! $skip_lexicon; then
    place "$lexicon" "$data_dir/lexicon.bin" 0644
elif [[ -e $data_dir/lexicon.bin ]]; then
    # A lexicon of an older format is refused, and only fcitx5's log says so.
    echo "   no lexicon built: $data_dir/lexicon.bin is kept as it is. If an older kunchai"
    echo "   built it, this one may refuse it (fcitx5's log then says why) and offer only the"
    echo "   typed Latin; run ops/install.sh without --skip-lexicon to build it again."
else
    echo "   no lexicon installed: kunchai will offer only the typed Latin"
fi
place "$repo/data/LICENSE" "$data_dir/LICENSE" 0644
place "$repo/data/ATTRIBUTION.md" "$data_dir/ATTRIBUTION.md" 0644

echo "== installed"
echo "   $lib_dir/libkunchai.so"
echo "   $fcitx_dir/addon/kunchai.conf"
echo "   $fcitx_dir/inputmethod/kunchai.conf"
echo "   $data_dir/"
echo "Next: ops/enable.sh makes the running fcitx5 see kunchai and adds it to your input methods."
echo "A running fcitx5 that already loaded an older libkunchai.so keeps it until it restarts."
