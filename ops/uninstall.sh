#!/usr/bin/env bash
# Removes what ops/install.sh put in place. Keeps the user's memory
# (~/.local/share/kunchai/memory.tsv and any memory.tsv.unreadable-* beside it), and does not
# change the fcitx5 input method group:
# remove kunchai from it first in fcitx5's configuration tool if it is listed there.
#
#   ops/uninstall.sh
#
# PREFIX_HOME replaces $HOME as the root, for testing against a fake home.
set -euo pipefail

if [[ $# -ne 0 ]]; then
    echo "uninstall.sh: takes no arguments" >&2
    exit 2
fi

home=${PREFIX_HOME:-$HOME}
data_dir=$home/.local/share/kunchai

for file in \
    "$home/.local/lib/fcitx5/libkunchai.so" \
    "$home/.local/share/fcitx5/addon/kunchai.conf" \
    "$home/.local/share/fcitx5/inputmethod/kunchai.conf" \
    "$data_dir/lexicon.bin" \
    "$data_dir/LICENSE" \
    "$data_dir/ATTRIBUTION.md"; do
    if [[ -e $file ]]; then
        rm -f -- "$file"
        echo "removed $file"
    fi
done

# Directories install.sh may have made; each goes only if nothing else is left in it.
for dir in \
    "$data_dir" \
    "$home/.local/share/fcitx5/inputmethod" \
    "$home/.local/share/fcitx5/addon" \
    "$home/.local/lib/fcitx5"; do
    if [[ -d $dir ]]; then
        rmdir --ignore-fail-on-non-empty -- "$dir"
    fi
done

# What kunchai learned of the user's picks stays, with any copy set aside as unreadable.
for kept in "$data_dir"/memory.tsv*; do
    if [[ -e $kept ]]; then
        echo "kept $kept"
    fi
done
echo "A running fcitx5 keeps a loaded kunchai until it restarts."
