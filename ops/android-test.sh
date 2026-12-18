#!/usr/bin/env bash
# Builds the Android app and runs its tests on a private, headless emulator:
#
#   ops/android-test.sh            build, boot the emulator if needed, install, test
#   ops/android-test.sh --keep     the same, and leave the emulator running afterwards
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

# ---- The launcher shows the loaded lexicon ----------------------------------------------------
echo "== launcher"
"$adb" -s "$serial" shell am start -W -n "$app/org.saacoop.kunchai.MainActivity" >/dev/null
shown=""
for _ in $(seq 1 20); do
    "$adb" -s "$serial" shell uiautomator dump /sdcard/kunchai-ui.xml >/dev/null 2>&1 || true
    shown=$("$adb" -s "$serial" shell cat /sdcard/kunchai-ui.xml 2>/dev/null || true)
    printf '%s' "$shown" | grep -q 'words' && break
    sleep 1
done
if printf '%s' "$shown" | grep -q 'lexicon.bin.*words'; then
    echo "PASS the launcher shows the loaded lexicon"
else
    echo "FAIL the launcher shows the loaded lexicon"
    status=1
fi

if [ "$status" = 0 ]; then echo "== all passed"; else echo "== FAILED"; fi
exit "$status"
