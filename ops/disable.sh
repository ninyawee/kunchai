#!/usr/bin/env bash
# Takes kunchai out of every fcitx5 input method group that has it, through fcitx5's D-Bus
# controller. Run it yourself, in a terminal, before ops/uninstall.sh. It asks before
# changing anything. It is the undo of ops/enable.sh.
#
# What it does, and how to do it by hand:
#   C="busctl --user call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1"
#   1. $C InputMethodGroups                        the groups' names, e.g. "Default"
#   2. $C InputMethodGroupInfo s Default           a group's layout and input methods
#   3. $C SetInputMethodGroupInfo 'ssa(ss)' Default us 1 keyboard-us ""
#                                                  the same list without kunchai
# fcitx5 writes its profile itself at step 3. Never edit ~/.config/fcitx5/profile while
# fcitx5 runs: it rewrites the file and drops the edit.
set -euo pipefail

if [[ ! -t 0 || ! -t 1 ]]; then
    echo "disable.sh changes your input method setup; run it yourself in a terminal." >&2
    exit 2
fi
for tool in busctl jq; do
    if ! command -v "$tool" >/dev/null; then
        echo "disable.sh needs $tool" >&2
        exit 1
    fi
done

call() {
    busctl --user --json=short call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 "$@"
}

# On its own line, so that a failed call stops the script: fcitx5 not running must not read
# as "kunchai is in no group".
if ! reply=$(call InputMethodGroups); then
    echo "disable.sh cannot reach fcitx5 on the session bus. Is it running? Nothing changed." >&2
    exit 1
fi
mapfile -t groups < <(jq -r '.data[0][]' <<<"$reply")
found=0
refused=0
for group in "${groups[@]}"; do
    info=$(call InputMethodGroupInfo s "$group")
    layout=$(jq -r '.data[0]' <<<"$info")
    mapfile -t names < <(jq -r '.data[1][][0]' <<<"$info")
    mapfile -t layouts < <(jq -r '.data[1][][1]' <<<"$info")

    items=()
    kept=()
    for i in "${!names[@]}"; do
        if [[ ${names[i]} != kunchai ]]; then
            items+=("${names[i]}" "${layouts[i]}")
            kept+=("${names[i]}")
        fi
    done
    if [[ ${#kept[@]} -eq ${#names[@]} ]]; then
        continue
    fi
    found=1
    if [[ ${#kept[@]} -eq 0 ]]; then
        echo "Group \"$group\" has only kunchai. A group cannot be left empty. Put a keyboard" >&2
        echo "in it first, then run this again; nothing changed in it. For a US keyboard:" >&2
        echo "  busctl --user call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 \\" >&2
        echo "    SetInputMethodGroupInfo 'ssa(ss)' \"$group\" us 2 keyboard-us \"\" kunchai \"\"" >&2
        refused=1
        continue
    fi

    echo "Group \"$group\" (layout ${layout:-none}) has: ${names[*]}"
    echo "It will become: ${kept[*]}"
    read -r -p "Change it? [y/N] " answer || answer=
    if [[ ${answer,,} != y && ${answer,,} != yes ]]; then
        echo "Group \"$group\" not changed."
        continue
    fi
    busctl --user call org.fcitx.Fcitx5 /controller org.fcitx.Fcitx.Controller1 \
        SetInputMethodGroupInfo 'ssa(ss)' "$group" "$layout" "${#kept[@]}" "${items[@]}"
    echo "kunchai is out of the group \"$group\"."
done

if [[ $found -eq 0 ]]; then
    echo "kunchai is in no input method group. Nothing to do."
fi
exit "$refused"
