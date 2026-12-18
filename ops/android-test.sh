#!/usr/bin/env bash
# Builds the Android app and runs its tests on a private, headless emulator:
#
#   ops/android-test.sh            build, boot the emulator if needed, install, test
#   ops/android-test.sh --keep     the same, and leave the emulator running afterwards
#
# The tests: the bridge test (Kotlin, JNI and the Rust session with the real lexicon, and the
# keyboard view's multi-touch handling), then typing cases on the keyboard itself (it is enabled
# and selected with `ime`; keys are tapped at the rectangles the debug build reports, and a
# debug-only activity reports what its fields hold), then the setup screen. The typing cases
# change the emulator's settings (rotation, dark mode) and delete the app's memory.tsv.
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
for arg in "$@"; do
    case "$arg" in
        --keep) keep=true ;;
        *) echo "usage: $0 [--keep]" >&2; exit 2 ;;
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
(cd "$repo/android" && ./gradlew --console=plain assembleDebug assembleDebugAndroidTest) \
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
stop() {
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
open_activity() {
    on am start -W -n "$activity" >/dev/null
    sleep 1
}

on ime enable "$ime" >/dev/null 2>&1 || { sleep 2; on ime enable "$ime" >/dev/null; }
on ime set "$ime" >/dev/null
on settings put system accelerometer_rotation 0
on settings put system user_rotation 0
on cmd uimode night no >/dev/null
# A known memory: none. The engine reads it when the service starts, so the process goes too.
on run-as "$app" rm -f files/kunchai/memory.tsv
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
check "a hardware keyboard goes through the same session" plain "คน" -1,-1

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
on am start -W -n "$app/org.saacoop.kunchai.MainActivity" >/dev/null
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
