#!/usr/bin/env bash
# Installs kunchai for the current user. Needs no root and touches no fcitx5 configuration.
#
#   ops/install.sh [--skip-lexicon]
#
# Builds the release addon (fcitx5/build) and, if data/lexicon.bin is missing, the lexicon.
# Then puts:
#   libkunchai.so                       in ~/.local/lib/fcitx5/
#   addon/kunchai.conf                  in ~/.local/share/fcitx5/  (Library= absolute, no .so)
#   inputmethod/kunchai.conf            in ~/.local/share/fcitx5/
#   lexicon.bin, LICENSE, ATTRIBUTION.md in ~/.local/share/kunchai/
#
# --skip-lexicon installs without a lexicon; kunchai then offers only the typed Latin.
# PREFIX_HOME replaces $HOME as the root of the install, for testing against a fake home.
# Making fcitx5 see the addon and adding it to the input method group is ops/enable.sh.
set -euo pipefail

repo=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
home=${PREFIX_HOME:-$HOME}
skip_lexicon=false

for arg in "$@"; do
    case $arg in
        --skip-lexicon) skip_lexicon=true ;;
        *) echo "install.sh: unknown argument '$arg'" >&2; exit 2 ;;
    esac
done

lib_dir=$home/.local/lib/fcitx5
fcitx_dir=$home/.local/share/fcitx5
data_dir=$home/.local/share/kunchai
build=$repo/fcitx5/build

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
cmake -S "$repo/fcitx5" -B "$build" -DCMAKE_BUILD_TYPE=Release
cmake --build "$build"

lexicon=$repo/data/lexicon.bin
if [[ ! -f $lexicon ]] && ! $skip_lexicon; then
    echo "== building the lexicon"
    (cd "$repo" && cargo run --release -p kunchai-lexgen -- build)
    if [[ ! -f $lexicon ]]; then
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
place "$build/bin/libkunchai.so" "$lib_dir/libkunchai.so" 0755

conf=$(<"$repo/fcitx5/addon/kunchai.conf.in")
conf=${conf//@KUNCHAI_LIBRARY@/$lib_dir/libkunchai}
conf=${conf//@KUNCHAI_VERSION@/$version}
generated=$(mktemp)
trap 'rm -f "$generated"' EXIT
printf '%s\n' "$conf" >"$generated"
place "$generated" "$fcitx_dir/addon/kunchai.conf" 0644
place "$repo/fcitx5/inputmethod/kunchai.conf" "$fcitx_dir/inputmethod/kunchai.conf" 0644

if [[ -f $lexicon ]] && ! $skip_lexicon; then
    place "$lexicon" "$data_dir/lexicon.bin" 0644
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
