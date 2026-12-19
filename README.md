<p align="center">
  <a href="docs/media/kunchai.mp4"><img src="docs/media/kunchai.gif" width="100%" alt="Kunchai — Type Thai by sound. An orange cat types maew for แมว and meow for เหมียว."></a>
</p>

<p align="center">
  <a href="#type-a-whole-sentence"><strong>Watch it type</strong></a> ·
  <a href="#is-it-faster">Typing comparison</a> ·
  <a href="#help-bring-kunchai-to-more-platforms">Build a port</a> ·
  <a href="#android"><strong>Build the Android APK</strong></a> ·
  <a href="#install-on-omarchy"><strong>Install on Linux</strong></a> ·
  <a href="#try-it-without-installing"><strong>Try the CLI</strong></a>
</p>

# Kunchai

Think **Pinyin for Thai**. Type karaoke-style Thai on an English keyboard, even if the keys have no Thai letters. If you already touch-type in English, you can keep the layout you know.

Type `maew` for **แมว** (cat). Type `meow` for **เหมียว** (what the cat says).

Kunchai is an offline Thai keyboard for Android and Linux. If you know how a Thai word sounds, type it in Latin letters on a US keyboard. Kunchai suggests Thai spellings as you go. Press **Space** to take the first one, or pick another from the list.

| You type | Kunchai suggests | Meaning |
| --- | --- | --- |
| `sawasdee` | สวัสดี | Hello |
| `wannee` | วันนี้ | Today |
| `rak` | รัก | Love |
| `ma4` | หมา | Dog 🐶 |

The `4` in `ma4` marks a rising tone. [Tone digits](#typing) are optional. You can also run words together and let Kunchai find the boundaries.

**Your typing stays on your device.** The Android keyboard and Linux fcitx5 addon share a Rust decoder and a local dictionary. Both remember the alternatives you choose.

## Type a whole sentence

**วันนี้หลังเลิกงานไปกินข้าวที่ร้านเดิมด้วยกันมั้ย**<br>
*Want to grab dinner at our usual place after work today?*

[![Keystroke replay of Kunchai composing a dinner invitation in Thai, correcting a typo and picking มั้ย with Tab](docs/media/sentence.gif)](docs/media/sentence.mp4)

Try it yourself. Press **Space** after each group to accept it. Kunchai joins the Thai words without adding spaces.

```text
wannee  langloekngan  paikinkaow  tee  raanderm  duaykan  mai
```

On the last group, `mai`, the first suggestion is **ใหม่** (“new”). Press **Tab** once to highlight **มั้ย**, the casual question ending, then **Space** to finish.

[Watch the MP4](docs/media/sentence.mp4) · This illustrated replay uses Kunchai’s actual suggestions with a fresh typing history. Your previous picks can change the order.

## Four tones with the same letters

Try typing `mai` with a different final digit each time. These were the first suggestions with a fresh history.

| Input | Thai | Meaning |
| --- | --- | --- |
| `mai1` | ใหม่ | new |
| `mai2` | ไม่ | no, or negation |
| `mai3` | มั้ย | casual question ending |
| `mai4` | ไหม | question ending |

Some words take fewer presses. For **เน็ต**, type `net` and press Space. That is four presses. Thai Kedmanee takes five including Shift for **็**.

## Is it faster?

[Watch the first-person keyboard replay with Thai narration](docs/media/typing.mp4) · [Time yourself](docs/typing/README.md#time-yourself) · [Download the results](docs/typing/travel.csv)

For **พรุ่งนี้ว่างไหมเราไปกินข้าวกัน**, Kedmanee used 30 presses and Kunchai used 39. The estimated distance traveled by all fingers went from 76 cm to 52 cm.

We replayed 15 everyday Thai messages. Kunchai produced 14 exactly with the chosen spellings and first-page candidates. The spelling `file` missed ไฟล์. Here are the totals for the **14 matches**.

| Measure | Thai Kedmanee | Kunchai |
| --- | ---: | ---: |
| Key presses, including Shift or candidate selection | 423 | 532 |
| Estimated finger travel | 10.15 m | 7.24 m |

Kunchai took **26% more presses** and **29% less modeled finger travel**. Travel was shorter on 13 of the 14 messages. Returning to the home row after every key reduces the estimated saving to 18%. Neither estimate tells you how fast a person types. Familiarity with the layout, reading suggestions and correcting mistakes all matter. See the [method and 365 additional phrase trials](docs/typing/README.md).

## Help bring Kunchai to more platforms

**Windows, macOS and iOS contributors are welcome.** Android and Linux work today. The other three platforms still need native keyboard integrations. [Open an issue](https://github.com/ninyawee/kunchai/issues/new) with the platform you want to tackle or a device you can test on.

A useful first pull request would connect one text field to the [shared Rust engine through its C API](crates/ffi/include/kunchai.h), load the dictionary offline, show the candidates for `mai` and commit the selected Thai word. The [Android keyboard](android/) and [Linux addon](fcitx5/) are working examples.

## Install on Omarchy

You need `git`, `rustup`, `cmake`, a C++ compiler (`base-devel`) and `fcitx5`, which Omarchy already runs. `ops/enable.sh` and `ops/disable.sh` also need `busctl` (part of systemd) and `jq`. `mise.toml` pins a `cmake` version; if you use mise, run `mise trust` and `mise install` in the checkout first.

```sh
ops/install.sh    # builds, then installs for your user only; no root, no config change
ops/enable.sh     # adds kunchai to your fcitx5 input methods; asks before it changes the list
```

Then switch to kunchai with Super+I. After that, a tap on Left Shift goes to fcitx5's keyboard input method and back; that types what the system layout gives, so it is plain Latin only while the layout is a Latin one. Both keys are Omarchy's defaults, read from its configuration; they have not yet been tried with kunchai on Hyprland (see "How good it is"). With the XKB option `shift:both_capslock_cancel` the Left Shift tap does nothing, with kunchai or without it: the key's release reaches fcitx5 as Caps Lock, not as Shift (seen in a test compositor). Drop that option, choose another key for `AltTriggerKeys` in fcitx5's configuration, or use Super+I. A tool that taps Left Shift through wtype before it types (voxtype with `wtype_shift_prefix`) does switch the input method, with that option or without it, at every call: its tap comes from wtype's own keymap (seen in a test compositor).

kunchai reads the letter keys as a US keyboard even when the system layout is Thai (for example a `us,th` layout switched with Caps Lock), so the layout can stay where it is. Right after the switch to Thai, the 2, 3 and backtick keys and a few shifted ones (Shift with 1, W, X, Z, M, `]`, `'` and backtick) give the Thai layout's punctuation until a key that types a Thai character is pressed, such as any lower-case letter (see the known limits in `docs/spec.md`). Other non-Latin layouts are not read this way.

Text that a tool types through wtype (dictation, a paste helper) is recognised by wtype's keycode numbering and left as sent, on any layout. Three things still go wrong, and `docs/spec.md` gives the measured rates under its known limits. A wtype call that starts with the Escape, Caps Lock or Insert key and types text after it, or a key you press yourself while the tool is still typing, gets some of its Thai characters replaced by Latin ones or digits (`ขับรถ` came out as `ขับร5`), on a US layout too. Right after a wtype call your own first key can be taken for one of the tool's: on the Thai layout a typed word then comes out wrong 2 to 6 times in 100 after Thai text of three to fifteen phrases.

fcitx5 keeps a separate input method for each window; to have one choice everywhere, set `ShareInputState=All` under `[Behavior]` in `~/.config/fcitx5/config`.

To remove it, run `ops/disable.sh`, which takes kunchai out of the input method list and asks first, then `ops/uninstall.sh`. That removes what `install.sh` put in place and keeps what kunchai learned from your picks: `~/.local/share/kunchai/memory.tsv`, and any `memory.tsv.unreadable-*` file set aside because it could not be read.

`install.sh` puts the addon in `~/.local/lib/fcitx5/`, two `.conf` files in `~/.local/share/fcitx5/`, and the lexicon in `~/.local/share/kunchai/`. `enable.sh` and `disable.sh` go through fcitx5's own D-Bus controller, so fcitx5 writes its profile itself. After installing a newer build over one fcitx5 has loaded, restart fcitx5 with `omarchy-restart-xcompose`.

## Typing

Type letters; the Latin stays underlined while candidates show in a popup.

| Key | What it does |
|---|---|
| Space or Enter | Commit the highlighted candidate. No space or newline is added. |
| 0 to 4, right after a letter | The tone of the syllable you just typed (see below). It stays in what you typed. |
| Down, Up, Tab, Shift+Tab | Move the highlight. PageDown and PageUp turn the page. |
| 1 to 6, after the highlight has moved | Commit that candidate of the page. |
| Shift+Enter | Commit the Latin letters as typed. |
| Backspace | Delete the last letter or tone digit. |
| Escape | Discard what is typed. |
| `'` | Force a syllable break: `mangai` is มาไง, `man'gai` is มันใกล้. |
| Punctuation | Commit the highlighted candidate, then type the character. |

**Digits no longer pick a candidate straight away.** This changes a habit: `kon2` used to commit the second candidate and now types `kon` with a falling tone. To pick by number, move the highlight first with Down, Up or Tab, then press 1 to 6: Down then `3` commits the third candidate. Or move the highlight onto the candidate and press Space. As soon as you type or delete a letter, or pick a candidate that leaves some of your letters, digits are tones again. The popup shows the numbers 1 to 6 beside the candidates only while digits pick them: they appear when you move the highlight and go when you type again.

**Typing a tone.** A digit right after a syllable says which tone it is spoken with: `0` mid (สามัญ), `1` low (เอก), `2` falling (โท), `3` high (ตรี), `4` rising (จัตวา). `ma0` is มา and `ma4` หมา; `mai2dai2` is ไม่ได้; `ka2` is ค่ะ and `ka3` คะ. `ma3` offers the words said high, มะ (as in ได้มะ) before ม้า; type `maa3` for ม้า. It is the tone you hear, not the mark you would write: ค่ะ is written with mai ek but said falling, so it is `2`. Tones are optional, and you can give one for some syllables only; without digits everything comes out as before. A consonant you write once for two syllables can stay shared with a digit before it: `sa1wa1dee0` is สวัสดี and `wa0nee3` วันนี้. It costs a little more than without the digit, so a reading that splits the letters at the digit can still come first when it is close (`to0nan3` gives ตอนั้น before ตอนนั้น); written out, the final always works (`sa1wat1dee0`, `wan0nee3`, `ton0nan3`). A tone that fits no word is not an error: the other words are still offered, lower down. A tone typed wrong puts the right word behind the words said with that tone, and now and then off the list; delete the digit to get it back. A much commoner word of another tone can still come first (`mee1` gives มี before หมี่). The digits 5 to 9, and a second digit in a row, are not tones: like punctuation they commit the first candidate and type themselves.

Spell the way Thai chat romanization goes: no tones unless you type them as digits, `ee` for อี, `oo` for อู, plain `k p t` for both ก/ค, ป/พ, ต/ท. `r` and `l` may swap and a cluster's second consonant may be dropped (`pai` for ปลาย). Words can run together without spaces.

When the first candidate is wrong, pick the right one. kunchai remembers the pick: a candidate that covers everything you typed is offered first after one or two picks. A candidate that covers only the first word is remembered as a choice for that word's letters, so it also shows up for those letters inside other things you type; picking the usual word once puts that back. Accepting the first candidate teaches it nothing. A pick is remembered for the letters without their tone digits: a word picked twice at `kao4` is also the first candidate for `kao`.

The last candidate on the first page is always the Latin as typed. A candidate that covers only the start of what you typed commits that word and keeps the rest.

Words you have started but not finished are offered completed: `sawasd` offers สวัสดี, `kobk` ขอบคุณ. When what you typed already spells a reading in full, that reading stays first and the completions come after it, unless you picked the same completion there, after the same word, twice.

## How good it is

Measured on 2026-12-18 against 1,270 test cases (`eval/gold.tsv`). All but three were written without looking at the engine's output; `eval/README.md` names the three:

- Clear cases (`must`, 1,110 of them): the right text is the first candidate 95.0% of the time, and among the first three 99.7%.
- Over all 1,270, which include 143 slips and hard cases: 90.2% first, 98.3% among the first three.
- The examples this project started from: 13 of 17 are first, 15 are in the first three. The four that are not, and why, are in `docs/spec.md` under "Not met yet".
- Typed tones, on the 1,220 one-piece cases: with the right tone after every syllable the right text is first 97.8% of the time (91.2% without digits) and never lower than without; with one tone typed wrong it is still first 77.4% of the time and among the first three 94.2%. The tones are the lexicon's own, so this says what a typed tone does, not how often the lexicon's tone is right. Eight more cases, whose usual spelling writes a consonant once for two syllables (`sawadee`), are first with a digit after each syllable too (`sa1wa1dee0`).
- A 40-letter buffer converts in about 1 ms (2 ms at worst in the measurements); the lexicon loads in about 25 ms. These were timed by hand on the real lexicon; the speed test in CI uses a made-up lexicon of the same size.

Run it yourself, after building the lexicon as shown below: `cargo run --release -p kunchai-cli -- eval --lexicon data/lexicon.bin eval/gold.tsv`.

It was tested end to end in an isolated Wayland session (sway) with foot, GTK4 and Qt6 applications. It has not yet been typed with on Hyprland itself, in Chrome or Electron applications, or under X11. Known limits are listed at the end of `docs/spec.md`.

## Try it without installing

```sh
cargo run --release -p kunchai-lexgen -- build          # makes data/lexicon.bin
cargo run --release -p kunchai-cli -- decode --lexicon data/lexicon.bin kunmaechop
cargo run --release -p kunchai-cli -- repl --lexicon data/lexicon.bin
```

## Android

Kunchai works with touch, Bluetooth and USB keyboards. Type `kon` and press Space to accept คน. To choose another candidate, press Down or Tab, then its number. A digit typed immediately after a syllable marks its tone.

The keyboard runs offline, requests no network permission and keeps learned choices on your phone. The setup screen supports English and Thai. See [Android shell](docs/spec.md#android-shell-android-cratesffi) for key behavior and current limits.

### Build the APK

You need the Android SDK with `platforms;android-35`, `build-tools;35.0.0`, `ndk;27.1.12297006` and `cmake;3.22.1` (for the emulator test also `platform-tools`, `emulator`, `cmdline-tools` and `system-images;android-35;google_apis;x86_64`), Java 17 (`mise.toml` pins it), and the Rust targets `aarch64-linux-android` and `x86_64-linux-android` (`rustup target add` them). Gradle finds the SDK through `ANDROID_HOME` or `sdk.dir` in `android/local.properties`, and cargo on the `PATH`, or through `kunchai.cargo=<path>` in `android/local.properties` (not committed).

```sh
(cd android && ./gradlew assembleDebug lint test)  # build the APK, run lint and JVM tests
ops/android-test.sh                               # the same, then the bridge and typing tests on a private emulator
```

The debug APK is `android/app/build/outputs/apk/debug/app-debug.apk`. It supports Android 8.0 (API 26) and later on arm64-v8a and x86_64. To update an existing installation with `adb install -r`, use the same signing key.

### Install and enable

Enable Developer options by tapping Build number seven times in Settings → About phone. Turn on USB debugging, connect the phone and authorize the computer. From the repository root, run

```sh
adb devices                                                        # the phone should be listed
adb install -r android/app/build/outputs/apk/debug/app-debug.apk   # the debug build, org.saacoop.kunchai.debug
```

Then open kunchai on the phone and follow its three steps: turn kunchai on in the system's keyboard list (Android warns that a keyboard can read what you type; kunchai has no internet access), choose it as the keyboard in use, and try it in the field below. The same can be done from the computer with `adb shell ime enable org.saacoop.kunchai.debug/org.saacoop.kunchai.KunchaiIme` and `adb shell ime set` with the same name. The debug build answers a debug broadcast that only adb's shell can send (the tests read the keys' positions with it); there is no release signing set up yet.

### Physical keyboards

With a Bluetooth or USB keyboard and Android's "Use on-screen keyboard" off, a tap on a text field brings a bar at the bottom of the screen instead of the keys. It shows the candidates while you type, and otherwise one key, `ก│A`: tap it to switch between kunchai and plain Latin, as on the touch keyboard. No key of the physical keyboard does that; Android's own shortcut changes to another keyboard (Ctrl+Space on the emulator, between kunchai and Gboard).

Android gives a physical keyboard a layout for each on-screen keyboard; see Settings, System, Keyboard, Physical keyboard. For kunchai it should be English (US). A build before this one let Android 15 choose Thai (Kedmanee), and Android keeps choosing that, for every keyboard, until the phone restarts after the update. It does not matter for typing: on a layout that is not Latin kunchai reads the keys by where they are, as a US keyboard, in every field, passwords and numbers included. Only AltGr and the keypad still follow the Thai layout until the restart. Where Android shows these settings, and its shortcut, can differ between phones.

### Test coverage

A user reported smooth typing on a physical phone. The automated layout, candidate bar and field tests use Android 15 on an x86_64 emulator with simulated hardware keyboards.

One Gradle command builds everything: it runs cargo for both Android targets and `kunchai-lexgen` for the lexicon, which the APK carries as a separate file. `ops/android-test.sh` keeps every Android tool private to the checkout (its AVD, adb keys and debug keystore under `target/android-home`, its own adb server on port 5038), boots a headless emulator on port 5584 when none is running, refuses any device that is not that emulator, and prints PASS or FAIL per case. `--offline` keeps Gradle off the network and `--keep` leaves the emulator running. Its typing cases change the emulator's rotation, dark mode and "Use on-screen keyboard" setting, make two `uinput` keyboards and give one a Thai layout, and clear the app's memory and its mode (kunchai or plain Latin).

## How it is built

- `crates/core`: everything that decides what you get. Sounds, the lexicon format, the table of Latin spellings, the decoder, the memory, and the key-in, state-out session. It has no dependencies and is built without the standard library, so it cannot read a file or the clock; CI builds it for a target that has no standard library to hold that. It also builds for WebAssembly.
- `crates/lexgen`: builds `data/lexicon.bin` from the snapshots in `data/sources/`.
- `crates/ffi` and `fcitx5/`: a C interface over the core, and a one-file fcitx5 addon on top of it.
- `android/`: the Android app, a Kotlin shell over the same C interface through one JNI file.
- `crates/cli`: the `kunchai` command, for trying the decoder and running the evaluation.
- `docs/spec.md` says what the system has to be. `REPO.md` says where each idea lives.

## Licences

Code is MIT (`LICENSE`).

The data under `data/` and the lexicon built from it are **CC BY-SA 4.0** (`data/LICENSE`), because the pronunciations come from Wiktionary. Word counts come from the Thai National Corpus and VISTEC-TP-TH-2021, more readings from Volubilis. One caveat: the Thai National Corpus counts are taken from PyThaiNLP, which labels them CC0; the corpus itself belongs to Chulalongkorn University, and nobody with legal training has checked that label or the choice of CC BY-SA 4.0 for the whole. `data/ATTRIBUTION.md` credits every source and `data/SOURCES.md` records where each file came from. The programs load the lexicon as a file at run time and never compile it in, so the code stays MIT.

## Where this departs from the house standard

This project follows `META_SOFTWARE.md`, with these departures:

| Standard | Here | Why |
|---|---|---|
| Desktop shell in GPUI | A C++ fcitx5 addon (`fcitx5/kunchai.cpp`) | An input method has no window of its own. On Linux it has to be a plugin of the input method framework, and fcitx5 loads C++ shared libraries. The file only maps keys and draws what the core's session returns. |
| `unsafe_code = "forbid"` everywhere | `crates/ffi` allows `unsafe` | A C interface cannot be written without it. It is the only crate that may, and a guard test checks that. |
| `core/store` with PostgreSQL | No store crate | There is no database. The lexicon is one read-only file built by `crates/lexgen`; the memory is one small text file that `crates/ffi` reads and writes. |
| `interfaces/desktop`, `interfaces/wasm`, `interfaces/web` | None yet | No desktop window or web page is in scope. The core does build for `wasm32-unknown-unknown`, and CI checks it, so a web front end can be added. |
| GitLab merge requests (`glab`) | GitHub pull requests (`gh`) and GitHub Actions | The repository lives on GitHub. |
| Anneal on the core, and on any `unsafe` granted as an exception | Not used on either | Not set up for this project yet. The `unsafe` in `crates/ffi` is covered by tests only. |
| `mise.toml` pins every tool the repo calls | It pins `worktrunk`, `cmake` and `java` (for the Android build). The Android SDK, NDK and Gradle are not in it: Gradle comes from its wrapper, the SDK from Android's own installer. `git`, `rustup`, `gh`, `jq`, `busctl` and a C++ compiler come from the system | The Rust toolchain is pinned in `rust-toolchain.toml`. The addon has to be built with the system's compiler against the system's fcitx5, and `busctl` and `jq` are only used by `ops/enable.sh` to talk to the fcitx5 that is running. |
| The CI image tag equals the toolchain channel | One job installs the pinned channel with an action, the other with `rustup` inside `archlinux:base-devel` | The addon job needs Arch's fcitx5 headers, and there is no image with both. A guard test checks that every job that builds Rust uses the channel in `rust-toolchain.toml` and nothing else. |
| (This repo's own rule: each domain's check runs in CI) | `ops/test-install.sh` is run by hand | It checks that the build leaves a read-only checkout alone, which means nothing for root, and the CI container runs as root. The script refuses to run as root. |
| The standard's layout | Rust crates in `crates/`, platform code in `android/` and `fcitx5/`, checks in `ci/guard/` | The existing build scripts and workspace checks use these paths. |
| A licence question is looked up in FourCorners and cited | No lookup was made. The data licence was chosen from the sources' own licence pages | FourCorners covers Thai law; these are Creative Commons terms. See the caveat under Licences. It is Ben's to confirm. |
