# kunchai: what the system has to be

kunchai is a Thai input method. The user types Thai the way it sounds, in Latin letters on a US keyboard, and gets Thai script: `kon` gives คน, `kunmaechop` gives คุณแม่ชอบ. It runs as an fcitx5 input method on Omarchy (Arch Linux, Hyprland, Wayland).

## The user's spelling

The target is casual Thai chat romanization ("karaoke Thai"), as this user writes it:

- No tones. Vowel length is rarely marked.
- Plain `k`, `p`, `t` for both the aspirated and unaspirated sounds (`kon` คน, `tee` ที่, `pai` ไป). `kh`, `ph`, `th` mean aspirated only; `g`, `bp`, `dt` mean unaspirated only.
- `ee` is อี and `oo` is อู (`wannee`, `doo`), the chat way, not the textbook way.
- `r` and `l` swap, and the second consonant of a cluster is often dropped (`lok` โรค, `pai` ปลาย).
- Words are often run together with no spaces.

These are the user's own examples. All but the three marked as slips are meant to come out as the first candidate. Four do not yet; see "Not met yet" under the table.

| Typed | Expected |
|---|---|
| `kon` | คน |
| `narak` | น่ารัก |
| `kraikinkaikai` | ใครกินไข่ไก่ |
| `kunmaechop` | คุณแม่ชอบ |
| `anakot` | อนาคต |
| `kunmae` | คุณแม่ |
| `lokpaiprasat` | โรคปลายประสาท |
| `popainai` | พ่อไปไหน |
| `mainaloei` | ไม่น่าเลย |
| `taksin`, `thaksin` | ทักษิณ |
| `wannee penngaibang ngannakmai` | วันนี้ เป็นไงบ้าง งานหนักไหม |
| `jor`, `maha noydi` | เจอ, มาหา หน่อยดิ |
| `doo meow tee hong rao pa` | ดู เหมียว ที่ ห้อง เรา ป่ะ |
| `angkrit`, `yipun` | อังกฤษ, ญี่ปุ่น |
| `wainee` (slip for `wannee`) | วันนี้ |
| `mankoimainaerok` (slip: extra `i`) | มันก็ไม่แน่หรอก |
| `yay` (slip for `yak`) | อยาก |

A slip is a typing error, not a spelling habit. The engine does not have to repair slips; they are tracked in the evaluation set as `stretch`.

**Not met yet.** Four examples are not the first candidate. Each is still reachable by picking, and a pick is remembered.

| Typed | First candidate now | Why |
|---|---|---|
| `kraikinkaikai` | ใครกินไก่ไข่ (the right text is second) | ไก่ ไข่ is a pair the formal corpus has; ไข่ไก่ after กิน is not. |
| `lokpaiprasat` | โลกไปประสาท | โรค ปลาย is in neither corpus, and โลก and ไป are far more frequent words. The right text is reached by picking โรค, then ปลาย, then ประสาท. |
| `popainai` | พอไปไหน | พอ and พ่อ sound the same, and พอ is the likelier word before ไป. Only the word after ไป tells them apart, which a word-pair model does not see. |
| `maha` in `maha noydi` | มหา (มาหา is second) | `maha` is its own buffer here. Typed as one buffer, `mahanoydi` gives มาหาหน่อยดิ. |

`crates/cli/src/eval.rs` holds this list with the reasons (`USER_NOT_MET_YET`), and `kunchai eval --gate` and the gate test both read it. A case leaves the list when it is fixed: the gate fails until it is taken off. A case joins it only on purpose, with the reason in the pull request.

## Parts

```
crates/core     the product: sounds, lexicon, decoder, session. No dependencies, and built
                without the standard library (`#![no_std]`), so it cannot do I/O.
crates/lexgen   builds data/lexicon.bin from data/sources, and makes those snapshots
crates/cli      `kunchai`: decode, explain, interactive line mode, evaluation run and its gates
crates/ffi      C ABI over the core, and the host that reads files for it
fcitx5/         the fcitx5 addon: one C++ file over crates/ffi, its tests, its .conf files
data/           the source snapshots, where each came from, and their licences
eval/           the evaluation set
ops/            install, enable and uninstall on this machine, and the test of those scripts
```

## Sounds (`core::phon`)

A syllable is onset, glide, vowel, length, coda, packed in 16 bits as `Syl`. 21 onsets (20 consonants and the empty onset), 4 glides (none, r, l, w), 12 vowels (9 with a length contrast and 3 diphthongs), 9 codas. There is no tone. Loan finals fold: s and ch to `T`, l and r to `N`, f to `P`. `Syl` displays as broad IPA (`kʰon`).

## Thai spelling to sound (`core::thai`)

Three pure functions, all returning `Syl` sequences.

- `parse_ipa(ipa)` reads the IPA Wiktionary gives for a Thai word (`/ʔa˨˩.naː˧.kʰot̚˦˥/`), ignoring tone. It must read every IPA string in `data/sources/wiktionary.tsv`, apart from a listed handful with stated reasons.
- `read_respelling(text)` reads Wiktionary's hyphenated phonemic respelling (`อะ-นา-คด`), including its extra notation (mai taikhu with a tone mark to force a short vowel, phinthu for clusters and leading ห, a macron for a forced mid tone, en-dash separators). Gate: it agrees with `parse_ipa` of the same row on at least 99% of rows.
- `g2p(word, k)` reads ordinary spelling by rule and returns the k most likely readings: a memoised search over character positions where each edge is one written syllable, cheapest paths first. It never panics and always terminates, for any string. Gates, measured against the first pronunciation of each English-edition row in `data/sources/wiktionary.tsv`, vowel length ignored: first reading right on at least 88% of words; right within the first 3 on at least 94%; words of one or two syllables at least 96%. The same measurement on the Thai-edition-only rows is reported and gated at 85%. `crates/core/tests/thai_dictionary.rs` holds the gates tighter, at 99.9, 88.9, 95.2, 96.8 and 89.6: the last four are about one point under what was last measured (89.96, 96.25, 97.84 and 90.67), so a fall shows.

Rules cannot predict linking syllables (ผลไม้ phon-la-mai, รัฐบาล rat-tha-ban) or unwritten short a (ผลิต pha-lit). `g2p` returns those as costed alternatives; the dictionary settles them.

## Lexicon (`core::lexicon`, `crates/lexgen`, `data/`)

The lexicon is one file, `data/lexicon.bin`, built by `kunchai-lexgen build` from the snapshots in `data/sources/`. It is not committed. The same snapshots give the same bytes.

It holds, for each word: the Thai text, one or more readings (syllables and a penalty), and two counts, `formal` (edited text) and `casual` (chat and social posts). It also holds counts for word pairs, including a sentence boundary on either side, and, per register, the number of sentences the pairs were counted from. Counts are stored apart, per register; the decoder blends them.

**Where each kind of fact comes from**

| Fact | Source | Licence as stated upstream |
|---|---|---|
| Which strings are words | PyThaiNLP `words_th.txt`, filtered | CC0-1.0 (PyThaiNLP's label) |
| How a word is said | English and Thai Wiktionary via kaikki.org; Volubilis for words neither has | CC BY-SA 4.0 |
| How a word is said, when no dictionary has it | composition from dictionary words, then `core::thai::g2p` | ours |
| Formal counts and pair counts | Thai National Corpus lists mirrored by PyThaiNLP (`tnc_freq.txt`, TNC 2017 bigrams) | CC0-1.0 (PyThaiNLP's label; origin is Chulalongkorn University) |
| Casual counts and pair counts | VISTEC-TP-TH-2021, counted from its hand-segmented tweets | CC BY-SA 3.0 |
| Province and country names | thai-province-data; PyThaiNLP country list | MIT; CC0-1.0 |
| Words and readings the sources lack | `data/sources/extra.tsv`, written by hand. Each row with a hand-written reading says where the reading comes from; a row with none is read like any other word. A row is a word in its own right, not a phrase added to make an evaluation case pass. | CC BY-SA 4.0 |

**Rules for the build**

- The candidates are the words of `words.tsv` and `extra.tsv`. A candidate enters the lexicon only if it has at least one reading. Words are Thai script only: no spaces, digits, dots or Latin letters; `ๆ` is not part of a word.
- Dictionary words keep the dictionary's readings, bound forms and compound-only forms removed, at penalty 0. Two exceptions. A reading that only says the word's letters by name (พบ as พอ-บอ) has a penalty large enough that it never beats an ordinary word. A Volubilis respelling that cannot be the word's is not used: its onsets do not fit the word's letters in order; or it is a rule reading cut short at the start or at the end, including a last syllable that lost its final consonant; or it has two or more syllables fewer than every rule reading.
- A candidate that no dictionary reads is dropped, not read by rule, when it is an abbreviation that lost its dots (the word list also has it with dots) or when every Wiktionary row for it is a bound form. A word listed in `extra.tsv` is never dropped this way.
- A word no dictionary has is read by composition from shorter dictionary words when it splits cleanly into them, except that a string that reads as one written syllable is never split. Otherwise it is read by `g2p`: the first reading, plus only those alternatives that add or drop an open short-a syllable, each with its cost difference as penalty. The cheaper of composition and rules wins, except that a split whose every piece has three or more characters is taken over rules however many pieces it has; its rule readings that only add open short-a syllables to a composed reading are kept after the composed ones (the linking syllable of ราช in เสด็จพระราชดำเนิน). A word read only by its letters' names is never a piece.
- Formal and casual counts are taken only for candidates: the corpus lists have tokeniser fragments, misspellings and one-off strings from single posts. The count snapshots keep only candidates, with every other word's tokens as one sum so the totals stay right, and record which candidates they were made for. The build warns, and the lexgen tests fail, when `words.tsv` or `extra.tsv` has changed since.
- Pair counts below a threshold are dropped: 5 for formal pairs, 2 for casual ones, recorded in `data/SOURCES.md`. The built file stays under 12 MB. `data/sources/` stays under 40 MB, and each file in it under 20 MB (`crates/lexgen/tests/snapshots.rs` says why).
- Profane words stay in. They are words the user types.

**Licence.** Code is MIT. Everything under `data/` and the built `lexicon.bin` are CC BY-SA 4.0, as a separate work the programs load as bytes at run time; `data/LICENSE` and `data/ATTRIBUTION.md` say so and name every source. `data/SOURCES.md` lists each snapshot file with its origin URL, the date taken, the SHA-256 of the upstream file, its licence, and the command that made it, or says the file was written by hand. Raw upstream files are never committed; they live in `data/raw/`, which is ignored.

**File format.** Owned by `core::lexicon`. It starts with a magic number and a version; `Lexicon::from_bytes` refuses anything else and never panics on bad bytes. Loading the full lexicon takes under 150 ms.

## Typed Latin to sound (`core::latin`)

A table of spellings people use for each sound, with a cost for each, turns a stretch of Latin letters into the syllables it could spell. Its settled points:

- Aspiration: bare `k p t` read as either sound at no cost difference worth ranking on; `kh ph th` aspirated only; `g bp dt` unaspirated only. `j` is จ, `ch` is ช/ฉ or จ.
- `r` prefers ร and `l` prefers ล; crossing costs a little. A cluster's second consonant may be missing at a cost.
- Vowel length is a soft cost, not free: a doubled or marked vowel (`ee oo aa ar`) prefers long, a single letter mildly prefers short.
- `ee` is อี, `oo` is อู. `u` is also short a in a closed syllable (`krub`, `gun`). `or` and `er` and `ur` are vowels (ออ, เออ), with `or` for เออ allowed at a higher cost.
- Finals collapse: `k g` → K; `t d s j ch th` → T; `p b f` → P; `n l r` → N.
- A consonant can serve as both the end of one syllable and the start of the next (`wanee` for วันนี้, `yangai` for ยังไง), at a cost.
- `'` in the buffer forces a syllable boundary (`mangai` มาไง, `man'gai` มันใกล้).
- Input is case-insensitive.

## Decoder (`core::decode`, `core::engine`, `core::memory`)

`Engine::convert(latin, left)` returns a `Conversion`: readings of the whole buffer (`full`), and one-word readings of its leading part (`prefix`).

- A reading is a path of lexicon words whose sounds the buffer can spell. Its cost is the sum, over its words, of the word's cost given the word before it (from blended formal and casual counts, with pair counts when the pair was seen and the word's own count otherwise), plus the spelling cost of each syllable, plus the reading's penalty, plus a fixed cost per word so that one long word beats the same sounds split into fragments.
- The word before the first word is `left.last_word`; with `left.at_start` it is the sentence boundary. No host sets `at_start` yet: a host cannot tell that a field is at the start of a sentence. The end of the buffer is weakly scored as a sentence end, so that after another word ไหม beats ไม่ at the end.
- `full` holds up to 5 distinct texts, best first. `prefix` holds up to 12 one-word readings of the buffer's start that are not already in `full`: first the words that begin a reading of the whole buffer, ordered by the cost of the best such reading at the length the word is read at (so the first word of the best reading leads, at the length that reading gives it), then the words that begin none, ordered by their own cost. Any other word offered at two lengths that differ by one trailing `h` or `r`, both leaving a readable rest, is offered at the shorter, so that the letter starts the next word.
- If no path covers the whole buffer, `full` is empty.
- All weights are fields of one `Weights` struct with defaults, so they can be tuned against `eval/`.
- `learn(latin, left, picked, over)` is called when the user deliberately picks a row that is not the first. `latin` is the whole buffer, `left` the context it was converted with, and `over` the first row offered. To the memory a word is its letters, its text and the word before it (for the first word of a pick, the word in `left`; any word, when none is known). The engine remembers the words of `picked` that `over` does not have on the same letters, and forgets, in the same context, the words of `over` that `picked` replaced on the letters `picked` covers.
- The remembered words are made cheaper, each by a bounded amount (16 nats at most). A first pick of new words while `over` still leads moves them half way. What that promises:
  - A row that covers the whole buffer is first after at most two picks, unless it was picked after a word and trails by more than the 16-nat limit.
  - On a memory with no earlier pick for those letters, a first pick leaves first, for that buffer, either the old first row or the row picked, never a third text.
  - A word picked from the start of the buffer is a choice for its own letters, not for the whole buffer: it is lifted no more than it takes to lead the one-word readings of those letters, so it leads the buffer it came from only if that was enough. After a word this holds for its first pick there; picked there again, it is lifted until it leads. A start word that no reading of the whole buffer begins with is remembered but not lifted.
  - A buffer whose letters hold no remembered spelling ranks exactly as before. With no `over`, the engine compares `picked` with its own first reading, and a row that already leads teaches nothing.
- Memory holds words, never phrases. It is exported and imported as plain text lines of six fields; lines of another shape are skipped. The host stores it. Memory never adds a word the buffer cannot spell.
- Speed: converting a 40-letter buffer takes under 15 ms in a release build on this machine; a 12-letter buffer under 3 ms. The test that holds this (`crates/core/tests/decode_speed.rs`) runs on a made-up lexicon of the real one's size.

The engine does not repair slips in this version.

## Session (`core::session`)

Key in, state out. One `Session` per text field; the engine is passed in with each key, so many sessions share one.

`handle_key(key, engine)` returns whether the key was consumed and any text to commit. A key that ends a composition and types a character comes back consumed, with the character at the end of the text, so the two reach the application as one string and cannot change order. A host must still handle text with "not consumed" by committing the text and then letting the key through, but the session does not ask for it. `view()` gives the preedit text, the current page of candidates, the highlighted row, and whether there are pages before and after.

**Display.** The preedit is the Latin as typed. The candidate list is: the `full` readings (at most 5 if the best is one word, at most 3 otherwise), then the `prefix` readings, then the `full` readings that cut left out, with the raw Latin as the last row of the first page and the rest of the readings on later pages. Every reading the engine returns is on some row. Page size is 6. If there are no readings at all, the raw Latin is the only row. The first row is highlighted. The highlight wraps: up from the first row goes to the last row of the last page, and down from the last row goes to the first.

**Keys while composing**

| Key | Effect |
|---|---|
| a–z, A–Z | Append, up to 64 letters; further letters are swallowed. |
| `'` | Append: a forced syllable boundary. |
| Space | Commit the highlighted row. No space is added. |
| Enter | Commit the highlighted row. No newline is sent. |
| Shift+Enter (main or keypad Enter) | Commit the Latin as typed. |
| 1–6 | Commit that row of the page. A digit with no row is swallowed. |
| Backspace | Delete the last letter. Deleting the only letter ends composing. |
| Escape | Discard the buffer. |
| Down, Tab / Up, Shift+Tab | Move the highlight, turning the page at its ends and wrapping at the ends of the list. |
| PageDown / PageUp | Next / previous page. |
| Left, Right, Home, End, Delete | Swallowed. |
| Any other printable character | Commit the highlighted row, then the first row of whatever is left, then the character itself, as one commit. The key is consumed. |
| A key with Ctrl, Alt, Super, Hyper or Meta held | Not consumed; the buffer stays. Shift, Caps Lock, Num Lock and AltGr only choose the character, and the key is handled as that character. |
| A key that types nothing and is not named above (F1, a bare modifier) | Not consumed; the buffer stays. |

Committing a row that uses only part of the buffer commits it and keeps composing the rest, with that word as the left context. After a commit of Thai text the last committed word becomes the left context for the next buffer. Committing the raw Latin, or a commit ended by a printable character, clears the left context.

**Learning.** When the user commits a row other than the first (a digit, a click, or moving the highlight and then committing), the engine is told with `learn`. Accepting the first row, committing the raw Latin, and the rows committed after the chosen one when a printable character ends the buffer teach nothing.

**Keys while not composing.** A letter starts a buffer. Every other key is not consumed, so Space types a space and digits type digits. Space keeps the left context; any other key that passes through clears it.

**Reset.** `reset()` discards the buffer and the left context and commits nothing. The host calls it on focus loss, on a client reset, and when the input method is switched away.

## fcitx5 addon (`fcitx5/`, `crates/ffi`)

- One C++ file subclassing `fcitx::InputMethodEngineV2`, exported with `FCITX_ADDON_FACTORY_V2(kunchai, ...)`, needing fcitx5 5.1.12 or later. It maps fcitx keys to session keys and renders the session's view; it holds no input logic. In a password field it does nothing: every key passes through.
- `crates/ffi` is a Rust static library with a hand-written C header. It is the only crate with `unsafe`. Every entry point catches panics and checks pointers; a panic disables that session and never unwinds into fcitx.
- The host side of file access lives in `crates/ffi`: it finds `lexicon.bin` (`$KUNCHAI_LEXICON`, then `kunchai/lexicon.bin` under `$XDG_DATA_HOME` and each of `$XDG_DATA_DIRS`) and keeps the user's memory in `$XDG_DATA_HOME/kunchai/memory.tsv`. `$KUNCHAI_ENGINE=toy` makes it use the dozen-word test engine instead of a lexicon; the addon's tests set it. If the lexicon cannot be loaded, the input method still loads, logs why once, and offers only the raw Latin. When it loads, one info line names the file, its word count and the load time.
- The memory file is written atomically, only when the engine learned something or a damaged file was moved aside, keeping the file's permissions (a new file is 0600) and following a symlink to its target. When the target's directory cannot be written, the symlink itself is replaced. Picks another process saved meanwhile are kept. A file that cannot be read in full, at load or at save, is moved aside to `memory.tsv.unreadable-<n>`, never overwritten, and reported once; what could be read is kept. If it cannot be moved, nothing is written. A failed save is logged once, not on every focus change. Only the save when fcitx5 stops waits for the disk.
- The preedit is shown in the application when it supports that, otherwise in the popup, and is flagged so that neither fcitx nor a Qt client commits it on focus loss.
- Focus loss, client reset and switching input method all call `reset()`. The addon never commits from `deactivate`: on Wayland that text lands in the next window.
- When not composing, compose-key sequences keep working: the addon passes keys through fcitx's compose handling as the keyboard engine does.
- **A Thai system layout.** fcitx5 hands the engine the keysym of the system's keymap, so with the XKB group on Thai (a `us,th` layout switched with Caps Lock, as Omarchy can be set up) the letter keys give Thai keysyms. kunchai types the same whichever group is active: it reads a key of the main block, from the backtick and digit row to the slash key, by position as US QWERTY, with Shift, and Caps Lock on letters, when the key comes from a Thai layout (below). Letters compose, digits pick rows, and every other key of the block is its US character, compose sequences included. A printable key the session does not consume is committed by the addon as its US character instead of being passed on, because the application would read the forwarded keycode in the Thai group. Keys with Ctrl, Alt, Super, Hyper or Meta, keys with AltGr, keys with no character (Return, BackSpace, Tab), keys outside the block (keypad, Space, arrows) and keycode 0 go by keysym as before. So do the keys of a Latin layout (Dvorak, Colemak, AZERTY, QWERTZ) and of every other non-Thai layout (Russian, Greek, Hebrew, Arabic and the rest), the keys of a virtual keyboard (below), and a layout set on kunchai's own entry in the fcitx5 group, which fcitx5 converts to before the engine sees the key. Other input methods are not changed, and a password field still gets every key as it is.
- **Which keys are read by position.** fcitx5 5.1 does not tell an addon which XKB group is active, so each key is checked against the three Thai layouts, Kedmanee, Pattachote and TIS-820.2538, as libxkbcommon compiles them from the system's xkeyboard-config when the addon loads (a few milliseconds; if none compiles, every key goes by keysym and a warning is logged). A key that gives a Thai character is read by position when one of these layouts gives that character at that key with that Shift and Caps Lock. A key whose character is not Thai but is what one of them gives there (the Thai 2 key gives `/`) is read by position only when the keys before it were: one guess for the whole fcitx5 process, since the group belongs to the keyboard and not to a field, updated on every key press in any field under any input method from the time the addon is loaded, and kept across fields and input method switches. A Thai character at a key where one of the layouts has it turns the guess on; on a key of the main block, a Latin letter, a letter of another script or any other character beyond ASCII that is not Thai (none of which a Thai layout has there) turns it off. ASCII digits and punctuation, a Thai character where no Thai layout has it, keys with no character, and keys with AltGr or a shortcut modifier leave it as it is.
- **Virtual keyboards.** A virtual keyboard brings its own keymap. wtype gives each new key of a call the next keycode up from the Escape key's (9, 10, 11, ...) and a key it sent before the same keycode again, and no layout or XKB option puts anything on keycode 9 but Escape (or Caps Lock, with `caps:swapescape`). So a key on keycode 9 that is not Escape, Caps Lock or Insert and has no Ctrl, Alt, Super, Hyper, Meta or AltGr starts a run, which lasts while each key is what the run put on its keycode or a new key on the next keycode; the keys of a run go by keysym and leave the guess alone. A key on keycode 9 that repeats the first key of a run may be that run's or the first key of a new call, so both are kept until a key fits only one. The first key that fits neither ends the run and is read as described above. Insert starts no run because Omarchy's emoji picker and clipboard history send Shift+Insert on that keycode and stop there.
- Tests run in-process against the test frontend with no D-Bus and no display, with the capability flags the Wayland frontend sets, and push a commit expectation before the first key that could commit.
- Install is per user and needs no root: the library in `~/.local/lib/fcitx5/`, the `.conf` files in `~/.local/share/fcitx5/addon/` and `inputmethod/` with `Library=` as an absolute path, the lexicon in `~/.local/share/kunchai/`. `ops/install.sh` does this and `ops/uninstall.sh` undoes it, leaving the user's memory file and any `memory.tsv.unreadable-*` beside it. The install builds the lexicon again unless `--skip-lexicon` is given, and `--build-dir <dir>` keeps every build product outside the checkout. `ops/test-install.sh` checks both scripts against a fake home. Adding kunchai to the user's input method group is a separate, explicit step through fcitx5's D-Bus controller (`ops/enable.sh`, which shows the change and asks first); nothing edits `~/.config/fcitx5/profile` by hand. Uninstalling does not take kunchai out of the group; `ops/disable.sh` does, the same way, and is run first. Omarchy's own input method menu cannot add kunchai, and `fcitx5-configtool` is not installed there.

## Command line (`crates/cli`)

- `kunchai decode <latin>...` prints the candidates for one buffer. Words separated by spaces are converted one by one, each with the one before as left context, and joined with spaces.
- `kunchai repl` reads lines and prints the conversion of each.
- `kunchai eval <file>` runs the evaluation set and prints, per tag and overall, how often the expected text is first and how often it is in the first three, then lists the failures. `--gate` exits 1 with a `CAUSE:` line when a gate is not met. `--half tune|held` runs only the tuning half (even line numbers) or the held-out half (odd).
- `kunchai explain <latin> [<thai>]` takes the best reading's cost apart word by word, with the cost of `<thai>` beside it.
- `--lexicon <path>` picks the lexicon. Otherwise the addon's own search is used (one function in `crates/ffi`), then `data/lexicon.bin` under the current directory. So after an install, a command without `--lexicon` uses the installed lexicon. `--toy` uses the dozen-word test engine and no lexicon. `--weight name=value` changes one field of the decoder's `Weights` for the run.
- Every command converts a line as a session would: the first piece with no word known before it, each later piece after the last word of the piece before. The command line does not load the user's memory, so after picks it can rank differently from the input method.

## Evaluation (`eval/`)

`eval/gold.tsv` holds one case per line: typed Latin, expected Thai, tags. It is written independently of the decoder, in this user's spelling style; `eval/README.md` names the three cases written after seeing decoder output. Tags: `user` (the examples above), `must` (has to pass), `stretch` (slips and hard cases, tracked but not gated), and a kind (`word`, `phrase`, `particle`, `name`).

Gates, checked by a test that builds the real lexicon from `data/sources` (`crates/cli/tests/gates_real.rs`): every `user` case is first, apart from the ones listed under "Not met yet" above; `must` cases are first at least 85% of the time and in the first three at least 95%. The test also holds each `must` number one point under its last measurement, so a fall of more than a point fails it. A change that lowers one by more than half a point says why in its pull request.

Measured on 2026-12-18 over 1,270 cases: `user` 13 of 17 first and 15 in the first three; `must` 1,054 of 1,110 first (95.0%) and 1,107 in the first three (99.7%). Over every case, the 143 `stretch` ones included: 1,146 first (90.2%) and 1,249 in the first three (98.3%).

## Out of scope for this version

Slip repair, a web front end, Windows and macOS, turning a doubled word into `ๆ`, Thai digits, and learning new words that are not in the lexicon.

## Known limits

- **Very fast key bursts.** With keys under about 10 ms apart, sent by a tool in a test compositor, foot and GTK4 sometimes drop one whole commit. fcitx5 sends every commit; the loss is after it, and the same happens with other input methods. Text is never reordered. Not seen at human typing speed.
- **Qt6 on native Wayland** keeps drawing a dropped preedit after the window loses and regains focus. Nothing is committed, and typing clears it. fcitx5's Korean engine shows the same in the same field.
- **Qt with the fcitx5 plugin** resets the input method when a shortcut moves the cursor (Ctrl+E in a line edit), so the buffer is dropped, where the key table says a chord leaves it. Nothing is committed.
- **Punctuation right after the XKB group changes to Thai.** A key on which the Thai layout gives something other than a Thai character is read by keysym until a key that gives a Thai character is pressed: with Kedmanee, any key of the block but the ones listed next. With Kedmanee the 2 key gives `/`, the 3 key `-` and the backtick key `_`, and Shift with 1, W, X, Z, M, `]`, `'` and backtick gives `+ " ) ( ? , . %`. Letters are read right. Leaving kunchai and coming back, or changing field, does not end it. On Omarchy this is the usual way into kunchai from English: Super+I twice lands on kunchai with the group on Thai. Reading those keys by position at once would change Latin layouts that have the same character on the same key: German, Spanish and British Shift+2 `"` would give `@`, Swiss Shift+1 `+` would give `!`, French Shift+`,` `?` would give `M`. The other way round, back on the US group nothing is affected, but on another group (QWERTZ, AZERTY, Russian) a punctuation key typed before any letter is read by position when a Thai layout has the same character there (German or Russian Shift+2 `"` gives `@`, as on Pattachote).
- **Virtual keyboards.** What wtype types goes through as sent. Right after a wtype call, the real keyboard's first key is taken for one of wtype's if it is on the keycode after the last one the call used, or on a keycode where the call put the very character that key gives; on the Thai group it is then typed as the character the Thai layout gives (Kedmanee `5` gives `ถ`), and so is the same key pressed again, and each key after it while it is on the next keycode up, until a key ends the run. With the first letter of a typed word as the first key, after random Thai texts of three to fifteen phrases of the evaluation set, 2 to 6 first keys in 100 are taken this way, more after longer texts (end to end, `kon` right after 40 texts of six to fifteen phrases came out as `าอ่อน` 5 times); after a call of one key (a Return, an emoji, one digit) it is the 1 key, so `1 2 3` typed next gives `ๅ/-`. On a Latin group the key types what it shows either way. A virtual keyboard whose keymap does not start at the Escape key's keycode (an on-screen keyboard) is read like the real one: a Thai character it sends on a key where a Thai layout has it is read as the US letter there, and ASCII it sends on a Thai punctuation key after Thai-group typing is read by position. ydotool sends the real keyboard's keycodes and is read as the real keyboard.
- **Two fcitx5 processes** saving memory within about a millisecond of each other can lose one process's newest picks. No file lock is taken.
- **Correcting one word at a time at the start of a sentence.** With no word before, a phrase the engine gets wrong is learned when the whole phrase is picked as one row, or its longest right part first. Picking it one short word at a time does not always teach it (13 of 93 such cases in the evaluation set never came first), because a word picked from the start is only lifted among the readings of its own letters. After another word, it is learned within two rounds.
- **A pick teaches other buffers too.** Memory holds words, so a word taught in one buffer can change the first row of another buffer that has the same letters in it. Measured by picking each of the 4,961 first-page rows of the evaluation set's pieces twice, each on an empty memory: the first row of some other piece changed about 2,700 times in all, 395 of them inside a word of that piece's own first reading (`crates/cli/tests/learn_real.rs` holds these as ratchets). Picking the right row there puts it back.
- **A word and the `h` or `r` after it.** In a small share of two-word buffers the first word, picked alone, takes a following `h` or `r` (`deehok`), because the best reading of the whole buffer reads it that way.
