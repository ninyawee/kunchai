#!/usr/bin/env bash
# Makes the running fcitx5 see an installed kunchai and adds it to the current input method
# group, through fcitx5's D-Bus controller. Run it yourself, in a terminal, after
# ops/install.sh. It asks before changing anything.
#
# What it does, and how to do it by hand:
#   C="busctl --user call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1"
#   1. $C Refresh                                  fcitx5 rereads addon and input method files
#   2. $C AvailableInputMethods                    kunchai must now be listed
#   3. $C CurrentInputMethodGroup                  the group's name, e.g. "Default"
#   4. $C InputMethodGroupInfo s Default           its layout and input methods
#   5. $C SetInputMethodGroupInfo 'ssa(ss)' Default us 2 keyboard-us "" kunchai ""
#                                                  the same list with kunchai appended
# fcitx5 writes its profile itself at step 5. Never edit ~/.config/fcitx5/profile while
# fcitx5 runs: it rewrites the file and drops the edit.
#
# If kunchai is not listed after Refresh, or a newer libkunchai.so was installed over one
# fcitx5 had already loaded, restart fcitx5 (on Omarchy: omarchy-restart-xcompose) and run
# this again.
set -euo pipefail

if [[ ! -t 0 || ! -t 1 ]]; then
    echo "enable.sh changes your input method setup; run it yourself in a terminal." >&2
    exit 2
fi
for tool in busctl jq; do
    if ! command -v "$tool" >/dev/null; then
        echo "enable.sh needs $tool" >&2
        exit 1
    fi
done

call() {
    busctl --user --json=short call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 "$@"
}

echo "Asking fcitx5 to reread its addon and input method files (Refresh)."
call Refresh >/dev/null

if ! call AvailableInputMethods | jq -e '.data[0] | map(.[0]) | index("kunchai")' >/dev/null; then
    echo "fcitx5 does not list kunchai. Is it installed (ops/install.sh)? If so, restart" >&2
    echo "fcitx5 (omarchy-restart-xcompose) and run this again." >&2
    exit 1
fi

group=$(call CurrentInputMethodGroup | jq -r '.data[0]')
info=$(call InputMethodGroupInfo s "$group")
layout=$(jq -r '.data[0]' <<<"$info")
mapfile -t names < <(jq -r '.data[1][][0]' <<<"$info")
mapfile -t layouts < <(jq -r '.data[1][][1]' <<<"$info")

for name in "${names[@]}"; do
    if [[ $name == kunchai ]]; then
        echo "kunchai is already in the group \"$group\". Nothing to do."
        exit 0
    fi
done

echo "Group \"$group\" (layout ${layout:-none}) has: ${names[*]}"
echo "It will become: ${names[*]} kunchai"
read -r -p "Change it? [y/N] " answer || answer=
if [[ ${answer,,} != y && ${answer,,} != yes ]]; then
    echo "Nothing changed."
    exit 0
fi

items=()
for i in "${!names[@]}"; do
    items+=("${names[i]}" "${layouts[i]}")
done
items+=(kunchai "")
busctl --user call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 \
    SetInputMethodGroupInfo 'ssa(ss)' "$group" "$layout" "$(( ${#names[@]} + 1 ))" "${items[@]}"

echo "Done. Switch to kunchai with your input method key (on Omarchy: Super+I)."
