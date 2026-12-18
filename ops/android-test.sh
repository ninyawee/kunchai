#!/usr/bin/env bash
# Builds the Android app and runs its tests on a private, headless emulator:
#
#   ops/android-test.sh            build, boot the emulator if needed, install, test
#   ops/android-test.sh --keep     the same, and leave the emulator running afterwards
#   ops/android-test.sh --offline  the same, with Gradle kept off the network
#
# The tests: the bridge test (Kotlin, JNI and the Rust session with the real lexicon, and the
# keyboard view's multi-touch handling), then typing cases on the keyboard itself (it is enabled
# and selected with `ime`; keys are tapped at the rectangles the debug build reports, and a
# debug-only activity reports what its fields hold), then the same from a hardware keyboard (two
# external keyboards made with `uinput`, one left with the layout Android gives it and one set
# to Thai Kedmanee, typed on with the on-screen keyboard hidden, where the bar alone is on
# screen), then the setup screen. The typing cases change the emulator's settings (rotation,
# dark mode, "Use on-screen keyboard"), give the second keyboard its layout and delete the
# app's memory.tsv.
#
# Every Android tool is kept private to this checkout: the AVD, adb's keys and the debug
# keystore live under target/android-home, adb talks to its own server on port 5038, and the
# only device it touches is the emulator it starts on port 5584 (emulator-5584). It never
# talks to the user's adb server, a phone that is plugged in, or ~/.android.
#
# Needs: the Android SDK in $ANDROID_HOME (default ~/Android/Sdk) with platform-tools,
# emulator, cmdline-tools, platforms;android-35, build-tools;35.0.0, ndk;27.1.12297006,
# cmake;3.22.1 and system-images;android-35;google_apis;x86_64; Java 17 in $JAVA_HOME; the
# Rust targets aarch64-linux-android and x86_64-linux-android; KVM.
#
# Prints PASS or FAIL per case and exits non-zero when any case fails.
set -euo pipefail

keep=false
gradle_flags=(--console=plain)
for arg in "$@"; do
    case "$arg" in
        --keep) keep=true ;;
        --offline) gradle_flags+=(--offline) ;;
        *) echo "usage: $0 [--keep] [--offline]" >&2; exit 2 ;;
    esac
done

repo=$(cd "$(dirname "$0")/.." && pwd)
export ANDROID_HOME=${ANDROID_HOME:-$HOME/Android/Sdk}
export ANDROID_USER_HOME="$repo/target/android-home"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
export ANDROID_ADB_SERVER_PORT=5038
unset ANDROID_SERIAL
adb="$ANDROID_HOME/platform-tools/adb"
emulator="$ANDROID_HOME/emulator/emulator"
avdmanager="$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager"
port=5584
serial="emulator-$port"
avd=kunchai35
image="system-images;android-35;google_apis;x86_64"
app=org.saacoop.kunchai.debug
mkdir -p "$ANDROID_AVD_HOME"

fail() { echo "CAUSE: $*" >&2; exit 1; }

[ -n "${JAVA_HOME:-}" ] || fail "JAVA_HOME is not set; point it at a Java 17 JDK."
[ -x "$adb" ] && [ -x "$emulator" ] || fail "no adb or emulator under $ANDROID_HOME."
[ -e /dev/kvm ] || fail "no /dev/kvm; the emulator needs KVM."

# ---- Build ------------------------------------------------------------------------------------
echo "== build"
(cd "$repo/android" && ./gradlew "${gradle_flags[@]}" assembleDebug assembleDebugAndroidTest) \
    || fail "the Gradle build failed (android/)."
apk="$repo/android/app/build/outputs/apk/debug/app-debug.apk"
test_apk="$repo/android/app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk"

# ---- Emulator ---------------------------------------------------------------------------------
# Only the emulator this script starts is ever addressed, by its serial, and only after
# checking that it is an emulator.
"$adb" start-server >/dev/null
started=false
if ! "$adb" devices | grep -q "^$serial[[:space:]]"; then
    if [ ! -d "$ANDROID_AVD_HOME/$avd.avd" ]; then
        echo "== create the AVD $avd in $ANDROID_AVD_HOME"
        echo no | "$avdmanager" create avd -n "$avd" -k "$image" -d pixel_6 >/dev/null \
            || fail "avdmanager could not create $avd."
    fi
    echo "== boot $avd headless on port $port"
    "$emulator" -avd "$avd" -port "$port" -no-window -no-audio -no-boot-anim \
        -no-snapshot-save -gpu swiftshader_indirect >"$ANDROID_USER_HOME/emulator.log" 2>&1 &
    started=true
fi
hk_pid=""
hk_dir=""
stop() {
    # The hardware keyboards go with the uinput command that made them.
    if [ -n "$hk_pid" ]; then
        exec {hk}>&- 2>/dev/null || true
        kill "$hk_pid" 2>/dev/null || true
        "$adb" -s "$serial" shell settings put secure show_ime_with_hard_keyboard 1 >/dev/null 2>&1 || true
    fi
    [ -n "$hk_dir" ] && rm -rf "$hk_dir"
    if [ "$started" = true ] && [ "$keep" = false ]; then
        "$adb" -s "$serial" emu kill >/dev/null 2>&1 || true
    fi
}
trap stop EXIT

"$adb" -s "$serial" wait-for-device
for _ in $(seq 1 180); do
    [ "$("$adb" -s "$serial" shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && break
    sleep 1
done
[ "$("$adb" -s "$serial" shell getprop sys.boot_completed | tr -d '\r')" = 1 ] \
    || fail "$serial did not finish booting (see $ANDROID_USER_HOME/emulator.log)."
hardware=$("$adb" -s "$serial" shell getprop ro.hardware | tr -d '\r')
qemu=$("$adb" -s "$serial" shell getprop ro.boot.qemu | tr -d '\r')
[ "$hardware" = ranchu ] || [ "$qemu" = 1 ] \
    || fail "$serial is not an emulator (ro.hardware=$hardware); refusing to touch it."

# ---- Install ----------------------------------------------------------------------------------
echo "== install"
# Another checkout signs with another debug key; on this emulator the old install just goes.
install() {
    "$adb" -s "$serial" install -r -t "$2" >/dev/null 2>&1 && return
    "$adb" -s "$serial" uninstall "$1" >/dev/null 2>&1 || true
    "$adb" -s "$serial" install -t "$2" >/dev/null || fail "installing $2 failed."
}
install "$app" "$apk"
install "$app.test" "$test_apk"

# ---- The bridge test --------------------------------------------------------------------------
echo "== bridge test (Kotlin, JNI and the Rust session, with the real lexicon)"
out=$("$adb" -s "$serial" shell am instrument -w "$app.test/org.saacoop.kunchai.BridgeTest" | tr -d '\r')
printf '%s\n' "$out" | grep -E '^(PASS|FAIL|BRIDGE:)' || true
status=0
if ! printf '%s\n' "$out" | grep -q '^BRIDGE: [0-9]* passed, 0 failed$'; then
    printf '%s\n' "$out" | grep -E '^(PASS|FAIL|BRIDGE:)' >/dev/null || printf '%s\n' "$out"
    echo "CAUSE: the bridge test failed: a FAIL line above names the case." >&2
    status=1
fi

# ---- The keyboard: typing cases --------------------------------------------------------------
# Debug builds answer two broadcasts (the shell holds DUMP, which both require): the keyboard
# reports every key's rectangle and the candidate strip's rows, and TypingTestActivity reports
# what each of its fields holds. Taps go to the coordinates the keyboard reports.
echo "== keyboard"
ime="$app/org.saacoop.kunchai.KunchaiIme"
activity="$app/org.saacoop.kunchai.TypingTestActivity"
on() { "$adb" -s "$serial" shell "$@" | tr -d '\r'; }
answer() { sed -e 's/^Broadcast completed: result=[-0-9]*, data="//' -e '/^"$/d'; }
dump() { on am broadcast -a org.saacoop.kunchai.debug.DUMP -p "$app" | answer; }
fields() { on am broadcast -a org.saacoop.kunchai.debug.FIELDS -p "$app" "$@" | answer | grep '^field' || true; }
field() { fields | awk -F'\t' -v n="$1" '$2 == n'; }
text_of() { field "$1" | cut -f7-; }
composing_of() { field "$1" | cut -f4; }
focused_of() { field "$1" | cut -f3; }
actions_of() { field "$1" | cut -f6; }
kv() { printf '%s\n' "$1" | awk -F'\t' -v line="$2" -v k="$3" '$1 == line { for (i = 2; i <= NF; i++) if (index($i, k "=") == 1) { print substr($i, length(k) + 2); exit } }'; }
row_text() { printf '%s\n' "$1" | awk -F'\t' -v n="$2" '$1 == "row" && $2 == n { print $7; exit }'; }
row_xy() { printf '%s\n' "$1" | awk -F'\t' -v n="$2" '$1 == "row" && $2 == n { print $3 " " $4; exit }'; }
row_of() { printf '%s\n' "$1" | awk -F'\t' -v t="$2" '$1 == "row" && $7 == t { print $2; exit }'; }

# Taps keys by id ("k", "space", "shift", "!" ...), each at the centre the keyboard reports.
tap() {
    local d cmd="" xy k
    d=$(dump)
    for k in "$@"; do
        xy=$(printf '%s\n' "$d" | awk -F'\t' -v id="$k" '$1 == "key" && $2 == id { print $3 " " $4; exit }')
        if [ -z "$xy" ]; then echo "  (no key '$k' on the keyboard)"; return 1; fi
        cmd="$cmd input tap $xy;"
    done
    on "$cmd" >/dev/null
}
# Types a word letter by letter (letters and digits are their own keys).
word() { local w=$1 i ids=(); for ((i = 0; i < ${#w}; i++)); do ids+=("${w:i:1}"); done; tap "${ids[@]}"; }

passed=0
failed=0
pass() { echo "PASS $1"; passed=$((passed + 1)); }
flunk() { echo "FAIL $1: $2"; failed=$((failed + 1)); }

# Waits until field $1 holds $2 (and, if given, its composing region is $3); prints what it holds.
wait_text() {
    local got comp i
    for i in $(seq 1 30); do
        got=$(text_of "$1"); comp=$(composing_of "$1")
        if [ "$got" = "$2" ] && { [ -z "${3:-}" ] || [ "$comp" = "$3" ]; }; then return 0; fi
        sleep 0.2
    done
    echo "<$got> composing <$comp>"
    return 1
}
# Case $1: field $2 should hold $3 with composing region $4 (-1,-1: none).
check() {
    local why
    if why=$(wait_text "$2" "$3" "$4"); then pass "$1"; else flunk "$1" "wanted <$3> composing <$4>, got $why"; fi
}
# Waits until the keyboard answers and is on screen, in a field where it composes ($1 = 1) or not,
# with its keys where they were a moment before. A keyboard that had to come up first is given
# time for the animation that slides it in, during which a tap lands below the key.
wait_keyboard() {
    local d i before="" now waited=false
    for i in $(seq 1 40); do
        d=$(dump)
        if [ "$(kv "$d" keyboard attached)" = 1 ] && [ "$(kv "$d" ime composes)" = "${1:-1}" ]; then
            now=$(printf '%s\n' "$d" | grep -E '^(keyboard|key.space)' | cut -f1-9)
            if [ "$now" = "$before" ]; then
                [ "$waited" = true ] && sleep 0.8
                return 0
            fi
            before=$now
        else
            waited=true
        fi
        sleep 0.25
    done
    return 1
}
# Empties every field and focuses field $1, with the keyboard up.
begin() {
    fields --ez clear true --es focus "$1" >/dev/null
    wait_keyboard "${2:-1}" || echo "  (the keyboard did not come up for field $1)"
}
# The typing activity, or the setup screen, in front: on top of the one task the two share,
# with the other finished if it was above.
open_activity() {
    on am start -W --activity-clear-top --activity-single-top -n "$activity" >/dev/null
    sleep 1
}
open_setup() { on am start -W --activity-clear-top --activity-single-top -n "$app/org.saacoop.kunchai.MainActivity" >/dev/null; }

on ime enable "$ime" >/dev/null 2>&1 || { sleep 2; on ime enable "$ime" >/dev/null; }
on ime set "$ime" >/dev/null
# The emulator has a keyboard of its own, so the touch keyboard shows only with this on.
on settings put secure show_ime_with_hard_keyboard 1
on settings put system accelerometer_rotation 0
on settings put system user_rotation 0
on cmd uimode night no >/dev/null
# A known memory: none, and the mode key as a new install has it, on kunchai. The service
# reads both when it starts, so the process goes too.
on run-as "$app" rm -f files/kunchai/memory.tsv shared_prefs/keyboard.xml
kill_app() {
    local pid
    pid=$(on pidof "$app" || true)
    [ -n "$pid" ] && on run-as "$app" kill -9 "$pid" || true
    sleep 2
}
kill_app
open_activity
begin plain

begin plain; word kon
check "kon is composed as typed" plain kon 0,3
tap space; check "kon then Space gives คน" plain "คน" -1,-1
begin plain; word sawasdee; tap space; check "sawasdee then Space gives สวัสดี" plain "สวัสดี" -1,-1
begin plain; word ma4; tap space; check "ma4 then Space gives หมา" plain "หมา" -1,-1
begin plain; word mai2dai2; tap space; check "mai2dai2 then Space gives ไม่ได้" plain "ไม่ได้" -1,-1
begin plain; word sawasd; tap space; check "sawasd then Space completes สวัสดี" plain "สวัสดี" -1,-1

begin plain; word kon; d=$(dump); second=$(row_text "$d" 1)
on input tap $(row_xy "$d" 1)
if [ -n "$second" ]; then check "kon then a tap on the second candidate commits it ($second)" plain "$second" -1,-1
else flunk "kon then a tap on the second candidate" "no second row in the strip"; fi

begin plain; word kon; tap backspace; check "Backspace takes the last letter of the buffer" plain ko 0,2
tap backspace backspace; check "Backspace through the buffer leaves nothing" plain "" -1,-1
word kon; tap space backspace; check "Backspace with no buffer deletes from the text" plain "ค" -1,-1

begin plain; word kon; tap period; check "a full stop after a word commits it with the stop" plain "คน." -1,-1

begin plain; word kon; tap symbols; tap '!'; check "the symbols page: ! after a word" plain "คน!" -1,-1
tap more; tap '€'; tap letters; check "the second symbols page, and back to the letters" plain "คน!€" -1,-1
d=$(dump); [ "$(kv "$d" keyboard page)" = LETTERS ] && pass "ABC goes back to the letters" || flunk "ABC goes back to the letters" "page $(kv "$d" keyboard page)"

begin plain; word ko; tap mode; word n; check "the mode key leaves a buffer as typed and types plain Latin" plain kon -1,-1
d=$(dump); if printf '%s\n' "$d" | grep -q '^row'; then flunk "plain Latin shows no candidates" "rows shown"; else pass "plain Latin shows no candidates"; fi
tap shift k o n; check "Shift capitalizes one letter" plain konKon -1,-1
xy=$(printf '%s\n' "$d" | awk -F'\t' '$1 == "key" && $2 == "shift" { print $3 " " $4; exit }')
on input swipe $xy $xy 900 >/dev/null; word ab; tap shift; word c
check "a long press on Shift locks the capitals until Shift again" plain konKonABc -1,-1
tap mode; begin plain; word kon; check "the mode key goes back to kunchai" plain kon 0,3

begin multi; word kon; tap enter; check "Enter in a multi-line field commits the buffer, no new line" multi "คน" -1,-1
tap enter; word ma4; tap space; check "Enter with no buffer is a new line" multi 'คน\nหมา' -1,-1
begin search; word kon; tap enter; check "Enter in a search field commits the buffer" search "คน" -1,-1
[ "$(actions_of search)" = 0 ] && pass "... and does not search yet" || flunk "... and does not search yet" "actions $(actions_of search)"
tap enter; sleep 0.5
[ "$(actions_of search)" = 1 ] && pass "Enter with no buffer runs the search action" || flunk "Enter with no buffer runs the search action" "actions $(actions_of search)"

begin password 0; word kon; check "a password field composes nothing" password kon -1,-1
d=$(dump); [ "$(kv "$d" ime learns)" = 0 ] && ! printf '%s\n' "$d" | grep -q '^strip' \
    && pass "a password field shows no candidates and learns nothing" || flunk "a password field shows no candidates and learns nothing" "$(printf '%s\n' "$d" | head -2)"
begin number 0; d=$(dump)
[ "$(kv "$d" keyboard page)" = SYMBOLS ] && pass "a number field opens on the symbols page" || flunk "a number field opens on the symbols page" "page $(kv "$d" keyboard page)"
tap 1 2 3; check "a number field takes digits straight" number 123 -1,-1
begin url 0; tap h comma; check "a URL field starts in Latin with / on the comma key" url "h/" -1,-1
begin nolearn; d=$(dump)
[ "$(kv "$d" ime learns)" = 0 ] && pass "a field that asks for no learning composes but learns nothing" || flunk "a field that asks for no learning" "learns $(kv "$d" ime learns)"

begin plain; word kon; fields --es uncompose plain >/dev/null; sleep 0.5; word sawasdee; tap space
check "the app finishing the composition resets the session; nothing is committed twice" plain "konสวัสดี" -1,-1
begin plain; word kon; tap space; word kon; fields --ei select 0 >/dev/null; sleep 0.5; word ma4; tap space
check "moving the cursor resets the session where the text was left" plain "หมาคนkon" -1,-1

begin plain; on input keyevent KEYCODE_K KEYCODE_O KEYCODE_N KEYCODE_SPACE
check "key events from adb (the virtual keyboard) go through the same session" plain "คน" -1,-1

# ---- A hardware keyboard ----------------------------------------------------------------------
# Two real input devices, external and with letter keys, made by Android's `uinput` command for
# as long as it runs: `input keyevent` above types from the virtual keyboard, which always has
# the US layout and never hides the touch keyboard. The first keeps the layout Android gives it
# for kunchai's subtype; the second is given Thai Kedmanee, which is what Android gave every
# keyboard before the subtype asked for a Latin one, and still gives on a phone that has not
# restarted since kunchai was updated.
hk_us="kunchai test keyboard"
hk_thai="kunchai Thai test keyboard"
kedmanee="com.android.inputdevices/com.android.inputdevices.InputDeviceReceiver/keyboard_layout_thai_kedmanee"
hk_dir=$(mktemp -d "$ANDROID_USER_HOME/hardware-keyboard.XXXXXX")
mkfifo "$hk_dir/in"
exec {hk}<>"$hk_dir/in"
"$adb" -s "$serial" shell -T uinput - <"$hk_dir/in" >"$hk_dir/log" 2>&1 {hk}>&- &
hk_pid=$!
hk_register() {
    printf '{"id": %s, "command": "register", "name": "%s", "vid": 4660, "pid": %s, "bus": "bluetooth", "configuration": [{"type": 100, "data": [1]}, {"type": 101, "data": [%s]}]}\n' \
        "$1" "$2" "$3" "$(seq -s, 1 127)" >&"$hk"
}
hk_register 1 "$hk_us" 22136
hk_register 2 "$hk_thai" 22137
# Linux key codes (input-event-codes.h) by the names the cases use.
declare -A hk_code=(
    [q]=16 [w]=17 [e]=18 [r]=19 [t]=20 [y]=21 [u]=22 [i]=23 [o]=24 [p]=25 [a]=30 [s]=31 [d]=32
    [f]=33 [g]=34 [h]=35 [j]=36 [k]=37 [l]=38 [z]=44 [x]=45 [c]=46 [v]=47 [b]=48 [n]=49 [m]=50
    [1]=2 [2]=3 [3]=4 [4]=5 [5]=6 [6]=7 [7]=8 [8]=9 [9]=10 [0]=11
    [space]=57 [enter]=28 [backspace]=14 [esc]=1 [tab]=15 [caps]=58 [shift]=42 [down]=108 [period]=52
    [slash]=53
)
# hk <keyboard> <key>...: presses and releases each key on keyboard 1 or 2. A word of letters
# and digits is typed key by key; +name holds a key down, -name lets it go, and ~seconds waits.
# Each event is written by itself and the wait between two is made here: the `delay` command of
# Android 15's uinput delays nothing, so events written together arrive microseconds apart.
hk() {
    local id=$1 t i
    shift
    hk_event() {
        printf '{"id": %s, "command": "inject", "events": [1, %s, %s, 0, 0, 0]}\n' "$id" "${hk_code[$1]}" "$2" >&"$hk"
        sleep 0.03
    }
    for t in "$@"; do
        case "$t" in
            +*) hk_event "${t#+}" 1 ;;
            -*) hk_event "${t#-}" 0 ;;
            "~"*) sleep "${t#"~"}" ;;
            *)
                if [ -n "${hk_code[$t]:-}" ]; then hk_event "$t" 1; hk_event "$t" 0
                else for ((i = 0; i < ${#t}; i++)); do hk_event "${t:i:1}" 1; hk_event "${t:i:1}" 0; done; fi ;;
        esac
    done
    sleep 0.3
}
# What the debug build says of the keyboard named $1: `latin` (its layout types Latin letters)
# and `k` (the character its K key gives, in hex).
hardware() { printf '%s\n' "$1" | awk -F'\t' -v name="name=$2" -v k="$3" '$1 == "hardware" && $NF == name { for (i = 2; i < NF; i++) if (index($i, k "=") == 1) { print substr($i, length(k) + 2); exit } }'; }
# Empties every field and focuses field $1, asking for the keyboard as a tap on the field does,
# with no keys on screen to wait for.
begin_hard() {
    local i
    fields --ez clear true --es focus "$1" >/dev/null
    for i in $(seq 1 40); do
        [ "$(kv "$(dump)" ime composes)" = "${2:-1}" ] && break
        sleep 0.25
    done
    sleep 0.5
}
# Whether the input method's window is on screen, as the window manager sees it.
ime_on_screen() {
    on dumpsys window windows | awk '
        /Window #[0-9]+ Window\{/ { ime = /InputMethod\}/ }
        ime && /isVisible=/ { shown = /isVisible=true/ ? 1 : 0; print shown; exit }'
}
# Waits until the strip alone is on screen with $1 as its first row; prints what is there.
wait_strip() {
    local i d
    for i in $(seq 1 30); do
        d=$(dump)
        if [ "$(kv "$d" keyboard attached)" = 1 ] && [ "$(kv "$d" keyboard keys)" = 0 ] \
            && [ "$(row_text "$d" 0)" = "$1" ] && [ "$(ime_on_screen)" = 1 ]; then return 0; fi
        sleep 0.2
    done
    echo "keyboard attached=$(kv "$d" keyboard attached) keys=$(kv "$d" keyboard keys), first row <$(row_text "$d" 0)>, window on screen=$(ime_on_screen)"
    return 1
}
# The ids of the keys the keyboard reports, on one line.
bar_keys() { printf '%s\n' "$1" | awk -F'\t' '$1 == "key" { printf "%s%s", sep, $2; sep = " " }'; }
# Waits until the bar is on screen with no candidates: the mode key alone, saying kunchai ($1 = 1)
# or plain Latin ($1 = 0); prints what is there.
wait_bar() {
    local i d
    for i in $(seq 1 30); do
        d=$(dump)
        if [ "$(kv "$d" keyboard attached)" = 1 ] && [ "$(kv "$d" keyboard keys)" = 0 ] \
            && [ "$(kv "$d" keyboard kunchai)" = "$1" ] && [ "$(bar_keys "$d")" = mode ] && ! grep -q '^row' <<<"$d" \
            && [ "$(ime_on_screen)" = 1 ]; then return 0; fi
        sleep 0.2
    done
    echo "keyboard attached=$(kv "$d" keyboard attached) keys=$(kv "$d" keyboard keys) kunchai=$(kv "$d" keyboard kunchai), its keys <$(bar_keys "$d")>, rows $(grep -c '^row' <<<"$d" || true), window on screen=$(ime_on_screen)"
    return 1
}
# The display's rotation in degrees, as the window manager has it.
rotation() { on dumpsys window displays | sed -n 's/.*mDisplayRotation=ROTATION_\([0-9]*\).*/\1/p' | head -1; }
# The centre of the first thing on screen whose text holds $1, read with uiautomator.
text_xy() {
    on uiautomator dump /sdcard/kunchai-ui.xml >/dev/null 2>&1 || true
    on cat /sdcard/kunchai-ui.xml 2>/dev/null | tr '>' '\n' \
        | sed -n "s/.* text=\"[^\"]*$1[^\"]*\".* bounds=\"\[\([0-9]*\),\([0-9]*\)\]\[\([0-9]*\),\([0-9]*\)\]\".*/\1 \2 \3 \4/p" \
        | awk 'NR == 1 { print int(($1 + $3) / 2), int(($2 + $4) / 2) }'
}

for _ in $(seq 1 20); do
    d=$(dump); [ -n "$(hardware "$d" "$hk_us" k)" ] && [ -n "$(hardware "$d" "$hk_thai" k)" ] && break
    sleep 0.5
done
if [ -z "$(hardware "$d" "$hk_thai" k)" ]; then
    flunk "two hardware keyboards are made with uinput" "$(cat "$hk_dir/log"; printf '%s\n' "$d" | grep '^hardware')"
else
    out=$(on "am instrument -w --no-hidden-api-checks -e device '$hk_thai' -e layout $kedmanee $app.test/org.saacoop.kunchai.BridgeTest")
    # An instrumentation stops the app it runs in, so the activity and the service start
    # again; the system binds a keyboard again only three seconds after it last bound it.
    sleep 3; open_activity; begin plain
    for _ in $(seq 1 20); do d=$(dump); [ "$(hardware "$d" "$hk_thai" k)" = e32 ] && break; sleep 0.25; done
    [ "$(hardware "$d" "$hk_thai" latin)" = 0 ] && [ "$(hardware "$d" "$hk_thai" k)" = e32 ] \
        && pass "a hardware keyboard can be given Thai Kedmanee (its K key gives า)" \
        || flunk "a hardware keyboard can be given Thai Kedmanee" "$(printf '%s\n' "$out" | grep LAYOUT); its K key gives U+$(hardware "$d" "$hk_thai" k)"
    [ "$(hardware "$d" "$hk_us" latin)" = 1 ] && [ "$(hardware "$d" "$hk_us" k)" = 6b ] \
        && pass "Android gives a hardware keyboard a Latin layout for kunchai (the subtype's hint)" \
        || flunk "Android gives a hardware keyboard a Latin layout for kunchai (the subtype's hint)" "its K key gives U+$(hardware "$d" "$hk_us" k); Android keeps the layout it chose for an older build until it restarts"

    # "Use on-screen keyboard" off, as on a phone with a keyboard attached: no keys on screen.
    on settings put secure show_ime_with_hard_keyboard 0
    for _ in $(seq 1 20); do [ "$(kv "$(dump)" ime suppressed)" = 1 ] && break; sleep 0.25; done
    # The bar comes when the app asks for the keyboard, before any key: from Android 16 a
    # request the service made for itself afterwards would not reach it. First an activity that
    # asks as it opens (the typing activity does: an implicit request, which Android's own rule
    # refuses while a hardware keyboard is there), then a field that asks as a tap on it does.
    on input keyevent KEYCODE_HOME; sleep 1; open_activity
    if why=$(wait_bar 1); then pass "with the on-screen keyboard off, an activity that asks for the keyboard as it opens gets the bar"
    else flunk "with the on-screen keyboard off, an activity that asks for the keyboard as it opens gets the bar" "$why"; fi
    hk 1 esc; sleep 0.5
    [ "$(ime_on_screen)" != 1 ] && pass "Escape with no buffer puts the bar away" \
        || flunk "Escape with no buffer puts the bar away" "the input method's window is on screen"
    begin_hard plain
    if why=$(wait_bar 1); then pass "with the on-screen keyboard off, a field that asked for the keyboard gets the bar with the mode key"
    else flunk "with the on-screen keyboard off, a field that asked for the keyboard gets the bar with the mode key" "$why"; fi
    for kb in 1 2; do
        [ "$kb" = 1 ] && on_kb="on a hardware keyboard" || on_kb="on a Thai-layout hardware keyboard"
        begin_hard plain; hk $kb kon
        check "$on_kb, kon is composed as typed" plain kon 0,3
        if why=$(wait_strip "คน"); then pass "$on_kb, the strip alone comes on screen with the candidates"
        else flunk "$on_kb, the strip alone comes on screen with the candidates" "$why"; fi
        hk $kb space; check "$on_kb, kon then Space gives คน" plain "คน" -1,-1
        if why=$(wait_bar 1); then pass "$on_kb, the bar stays after the commit, with the mode key"
        else flunk "$on_kb, the bar stays after the commit, with the mode key" "$why"; fi
        begin_hard plain; hk $kb ma4 space; check "$on_kb, ma4 then Space gives หมา" plain "หมา" -1,-1
        begin_hard plain; hk $kb mai2dai2 space; check "$on_kb, mai2dai2 then Space gives ไม่ได้" plain "ไม่ได้" -1,-1
        begin_hard nolearn; hk $kb kon down; sleep 0.3; d=$(dump); second=$(row_text "$d" 1)
        [ "$(kv "$d" strip choosing)" = 1 ] && [ "$(kv "$d" strip highlight)" = 1 ] \
            && pass "$on_kb, Down highlights the second row and numbers the rows" \
            || flunk "$on_kb, Down highlights the second row and numbers the rows" "$(printf '%s\n' "$d" | grep '^strip')"
        hk $kb 2
        if [ -n "$second" ]; then check "$on_kb, Down then 2 commits the second row ($second)" nolearn "$second" -1,-1
        else flunk "$on_kb, Down then 2 commits the second row" "no second row in the strip"; fi
        begin_hard plain; hk $kb kon backspace; check "$on_kb, Backspace takes the last letter" plain ko 0,2
        hk $kb esc; check "$on_kb, Escape drops the buffer" plain "" -1,-1
        hk $kb kon enter; check "$on_kb, Enter commits the first row" plain "คน" -1,-1
        hk $kb period 12; check "$on_kb, a full stop and digits with no buffer are typed as they are" plain "คน.12" -1,-1
        begin_hard plain; hk $kb +shift k -shift on; check "$on_kb, Shift types a capital into the buffer" plain Kon 0,3
        hk $kb esc caps kon caps; check "$on_kb, Caps Lock types capitals into the buffer" plain KON 0,3
        hk $kb esc
        # A key held down repeats, and the repeats go into the one buffer.
        begin_hard plain; hk $kb +a "~1.2" -a; held=$(text_of plain)
        if [[ "$held" =~ ^aaaa+$ ]] && [ "$(composing_of plain)" = "0,${#held}" ]; then pass "$on_kb, a key held down repeats into the buffer"
        else flunk "$on_kb, a key held down repeats into the buffer" "got <$held> composing <$(composing_of plain)>"; fi
        hk $kb esc
        # The key-up of a key the keyboard took is taken too, also when the app restarts input
        # in between: alone, the key-up of Enter would move the focus to the next field.
        begin_hard plain; hk $kb kon +enter; fields --es restart plain >/dev/null; hk $kb -enter
        check "$on_kb, Enter held while the app restarts input still commits once" plain "คน" -1,-1
        [ "$(focused_of plain)" = 1 ] && pass "$on_kb, ... and its key-up does not reach the app (the focus stays)" \
            || flunk "$on_kb, ... and its key-up does not reach the app (the focus stays)" "focused: $(fields | awk -F'\t' '$3 == 1 { print $2 }')"
    done

    # Fields that compose nothing. A keyboard with a Latin layout types through that layout;
    # one with a Thai layout is still typed by position, so a password is the Latin on the keys.
    begin_hard password 0; hk 1 kon1; check "on a hardware keyboard, a password field gets the keys as they are" password kon1 -1,-1
    [ "$(ime_on_screen)" != 1 ] && pass "the bar is not on screen in a field that can compose nothing" \
        || flunk "the bar is not on screen in a field that can compose nothing" "the input method's window is on screen"
    begin_hard number 0; hk 1 123; check "on a hardware keyboard, a number field takes digits" number 123 -1,-1
    begin_hard password 0; hk 2 +shift k -shift on1; check "a Thai-layout keyboard types Latin into a password field, by position" password "Kon1" -1,-1
    begin_hard number 0; hk 2 123; check "a Thai-layout keyboard types digits into a number field" number 123 -1,-1
    begin_hard url 0; hk 2 kon period com slash; check "a Thai-layout keyboard types Latin into a URL field" url "kon.com/" -1,-1
    if why=$(wait_bar 0); then pass "a URL field, which starts in plain Latin, has the bar with the mode key"
    else flunk "a URL field, which starts in plain Latin, has the bar with the mode key" "$why"; fi

    # Plain Latin from the bar's mode key, the only key the bar has: the mode can be seen and
    # changed with no touch keyboard, and it is kept as the touch keyboard's is.
    begin_hard plain; wait_bar 1 >/dev/null || true
    tap mode || true
    if why=$(wait_bar 0); then pass "a tap on the bar's mode key switches to plain Latin, and the bar says so"
    else flunk "a tap on the bar's mode key switches to plain Latin, and the bar says so" "$why"; fi
    hk 2 kon space; check "in plain Latin a Thai-layout keyboard types Latin, by position" plain "kon " -1,-1
    begin_hard plain 0
    if why=$(wait_bar 0); then pass "plain Latin is kept for the next field, with the bar on screen"
    else flunk "plain Latin is kept for the next field, with the bar on screen" "$why"; fi
    hk 1 kon space; tap mode || true
    if why=$(wait_bar 1); then pass "a tap on the bar's mode key goes back to kunchai"
    else flunk "a tap on the bar's mode key goes back to kunchai" "$why"; fi
    hk 1 kon space; check "... and the keys compose again" plain "kon คน" -1,-1
    # The cases after these need kunchai, whatever happened above.
    if [ "$(kv "$(dump)" ime latin)" = 1 ]; then
        tap mode || { on run-as "$app" rm -f shared_prefs/keyboard.xml; kill_app; open_activity; }
    fi

    # Landscape: the bar is made again and sits above the navigation bar's buttons.
    on settings put system user_rotation 1
    for _ in $(seq 1 20); do [ "$(rotation)" = 90 ] && break; sleep 0.5; done
    sleep 1
    begin_hard plain; hk 1 kon
    if why=$(wait_strip "คน"); then
        d=$(dump)
        [ "$(kv "$d" keyboard insetBottom)" -gt 0 ] 2>/dev/null && [ "$(kv "$d" keyboard width)" -gt 2000 ] 2>/dev/null \
            && pass "in landscape, the strip alone is on screen above the navigation bar" \
            || flunk "in landscape, the strip alone is on screen above the navigation bar" "$(printf '%s\n' "$d" | grep '^keyboard')"
    else flunk "in landscape, the strip alone is on screen above the navigation bar" "$why"; fi
    hk 1 space; check "in landscape, kon then Space on a hardware keyboard gives คน" plain "คน" -1,-1
    on settings put system user_rotation 0
    for _ in $(seq 1 20); do [ "$(rotation)" = 0 ] && break; sleep 0.5; done
    sleep 1

    # The service's process starts again and its first bar is in another activity, after a real
    # tap on that field: the bar must be above the navigation bar's buttons there too. (The
    # keyboard view is made when the bar is first shown, in a window made before.)
    kill_app
    open_setup
    xy=""
    for _ in $(seq 1 20); do xy=$(text_xy "Type here"); [ -n "$xy" ] && break; sleep 0.5; done
    if [ -z "$xy" ]; then
        flunk "a tap on the setup screen's field brings the bar" "no field with the hint 'Type here' on screen"
    else
        on input tap $xy
        if why=$(wait_bar 1); then pass "a tap on the setup screen's field brings the bar, before any key"
        else flunk "a tap on the setup screen's field brings the bar, before any key" "$why"; fi
        hk 1 kon
        if why=$(wait_strip "คน"); then
            d=$(dump)
            [ "$(kv "$d" keyboard insetBottom)" -gt 0 ] 2>/dev/null \
                && pass "the service's first bar in another activity is above the navigation bar (its bottom inset is $(kv "$d" keyboard insetBottom) px)" \
                || flunk "the service's first bar in another activity is above the navigation bar" "$(printf '%s\n' "$d" | grep '^keyboard' | cut -f1-12)"
        else flunk "the service's first bar in another activity is above the navigation bar" "$why"; fi
        hk 1 esc
    fi
    open_activity

    # "Use on-screen keyboard" on: the touch keyboard stays, and its strip shows the candidates.
    on settings put secure show_ime_with_hard_keyboard 1
    for _ in $(seq 1 20); do [ "$(kv "$(dump)" ime suppressed)" = 0 ] && break; sleep 0.25; done
    begin plain; hk 2 kon; d=$(dump)
    [ "$(kv "$d" keyboard keys)" = 1 ] && [ "$(row_text "$d" 0)" = "คน" ] \
        && pass "with the touch keyboard on screen, hardware keys show their candidates in its strip" \
        || flunk "with the touch keyboard on screen, hardware keys show their candidates in its strip" "keys=$(kv "$d" keyboard keys), first row <$(row_text "$d" 0)>"
    hk 2 space; check "with the touch keyboard on screen, kon then Space on the Thai-layout keyboard gives คน" plain "คน" -1,-1
fi
# The keyboards go; the cases below tap the touch keyboard.
exec {hk}>&-
kill "$hk_pid" 2>/dev/null || true
hk_pid=""
on settings put secure show_ime_with_hard_keyboard 1

begin plain; word kon; d=$(dump)
if [ "$(awk -F'\t' '$1 == "pagebutton" && $2 == "next" { print $5 }' <<<"$d")" = 1 ]; then
    on input tap $(awk -F'\t' '$1 == "pagebutton" && $2 == "next" { print $3 " " $4 }' <<<"$d")
    sleep 0.5; d=$(dump); first=$(row_text "$d" 0)
    if [ "$(kv "$d" strip choosing)" = 1 ] && [ "$(kv "$d" strip preedit)" = kon ]; then
        pass "the next-page button shows the next page and the session is choosing"
        tap 1; check "while choosing, 1 commits the first row of the page ($first)" plain "$first" -1,-1
    else
        flunk "the next-page button shows the next page" "$(printf '%s\n' "$d" | grep '^strip')"
    fi
else
    flunk "the next-page button" "kon has no second page"
fi

begin plain; word sawasdeekrapphomchuekunchaiyindeetiidairuujak; d=$(dump)
content=$(kv "$d" strip content); area=$(kv "$d" strip area); rows=$(grep -c '^row' <<<"$d" || true)
if [ -n "$content" ] && [ "$content" -gt "$area" ] && [ "$rows" = 6 ]; then
    pass "a long buffer's rows scroll in the strip instead of being cut"
    last=$(awk -F'\t' '$1 == "row" { t = $7 } END { print t }' <<<"$d")
    y=$(awk -F'\t' '$1 == "row" && $2 == 0 { print $4 }' <<<"$d")
    for _ in 1 2 3 4 5 6; do
        [ "$(awk -F'\t' '$1 == "row" && $2 == 5 { print $5 }' <<<"$d")" = 1 ] && break
        on input swipe 700 "$y" 150 "$y" 300 >/dev/null; sleep 0.3; d=$(dump)
    done
    if [ "$(awk -F'\t' '$1 == "row" && $2 == 5 { print $5 }' <<<"$d")" = 1 ]; then
        on input tap $(row_xy "$d" 5)
        check "the strip scrolls to its last row, the raw Latin, and a tap commits it" plain "$last" -1,-1
    else
        flunk "the strip scrolls to its last row" "$(grep '^strip' <<<"$d")"
    fi
else
    flunk "a long buffer's rows scroll in the strip" "content $content area $area rows $rows"
fi

# Landscape: the keyboard lays itself out again and reports the new rectangles.
on settings put system user_rotation 1
for _ in $(seq 1 20); do d=$(dump); [ "$(kv "$d" keyboard width)" -gt 2000 ] 2>/dev/null && break; sleep 0.5; done
sleep 1
begin plain; word kon; tap space; check "in landscape, kon then Space gives คน" plain "คน" -1,-1
on settings put system user_rotation 0
for _ in $(seq 1 20); do d=$(dump); [ "$(kv "$d" keyboard width)" -lt 2000 ] 2>/dev/null && break; sleep 0.5; done

# Leaving the app with a buffer: the Latin typed stays as plain text, nothing is converted, no
# composing text is left behind, and nothing is committed twice afterwards.
begin plain; word kon; on input keyevent KEYCODE_HOME; sleep 1.5; open_activity
wait_keyboard 1 || true
check "leaving the app leaves the buffer as the Latin typed, not composing" plain kon -1,-1
word kon; tap space; check "and typing after coming back commits once" plain "konคน" -1,-1

# Memory: a pick made twice leads after the process is killed and started again.
begin plain; word kon; d=$(dump); picked=$(row_text "$d" 2)
on input tap $(row_xy "$d" 2); wait_text plain "$picked" >/dev/null || true
begin plain; word kon; d=$(dump); n=$(row_of "$d" "$picked")
[ -n "$n" ] && on input tap $(row_xy "$d" "$n"); wait_text plain "$picked" >/dev/null || true
begin nolearn; word kon; d=$(dump); other=$(row_text "$d" 3)
for _ in 1 2; do
    begin nolearn; word kon; d=$(dump); n=$(row_of "$d" "$other"); [ -n "$n" ] && on input tap $(row_xy "$d" "$n"); sleep 0.5
done
on input keyevent KEYCODE_BACK; sleep 1
memory=$(on run-as "$app" cat files/kunchai/memory.tsv 2>/dev/null || true)
if grep -q "$picked" <<<"$memory"; then pass "hiding the keyboard saves the pick ($picked) to memory.tsv"
else flunk "hiding the keyboard saves the pick to memory.tsv" "memory.tsv: <$memory>"; fi
if grep -q "$other" <<<"$memory"; then flunk "picks in a no-learning field are not saved" "$other is in memory.tsv"
else pass "picks in a no-learning field ($other) are not saved"; fi
kill_app; open_activity; begin plain; word kon; d=$(dump)
first=$(row_text "$d" 0)
[ "$first" = "$picked" ] && pass "after the process is killed, the pick made before leads ($picked)" \
    || flunk "after the process is killed, the pick made before leads" "first row <$first>, picked <$picked>"

echo "KEYBOARD: $passed passed, $failed failed"
[ "$failed" = 0 ] || { echo "CAUSE: a keyboard case failed: its FAIL line above names it." >&2; status=1; }

# ---- The setup screen --------------------------------------------------------------------------
echo "== setup screen"
open_setup
screen() { on uiautomator dump /sdcard/kunchai-ui.xml >/dev/null 2>&1 || true; on cat /sdcard/kunchai-ui.xml 2>/dev/null || true; }
shown=""
for _ in $(seq 1 20); do shown=$(screen); grep -q 'In use' <<<"$shown" && break; sleep 0.5; done
if grep -q '✓ On' <<<"$shown" && grep -q '✓ In use' <<<"$shown"; then
    echo "PASS the setup screen shows kunchai on and in use"
else
    echo "FAIL the setup screen shows kunchai on and in use"
    status=1
fi
for _ in $(seq 1 8); do
    grep -q 'lexicon.bin.*words' <<<"$shown" && break
    on input swipe 540 1500 540 500 300 >/dev/null
    shown=$(screen)
done
if grep -q 'lexicon.bin.*words' <<<"$shown" && grep -q 'Wiktionary' <<<"$shown"; then
    echo "PASS the setup screen shows the loaded word list and its attribution"
else
    echo "FAIL the setup screen shows the loaded word list and its attribution"
    status=1
fi

if [ "$status" = 0 ]; then echo "== all passed"; else echo "== FAILED"; fi
exit "$status"
