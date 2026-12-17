# kunchai: what the system has to be

kunchai is a Thai input method. The user types Thai the way it sounds, in Latin letters on a US keyboard, and gets Thai script: `kon` gives คน, `kraikinkaikai` gives ใครกินไข่ไก่. It runs as an fcitx5 input method on Omarchy (Arch Linux, Hyprland, Wayland).

## The user's spelling

The target is casual Thai chat romanization ("karaoke Thai"), as this user writes it:

- No tones. Vowel length is rarely marked.
- Plain `k`, `p`, `t` for both the aspirated and unaspirated sounds (`kon` คน, `tee` ที่, `po` พ่อ). `kh`, `ph`, `th` mean aspirated only; `g`, `bp`, `dt` mean unaspirated only.
- `ee` is อี and `oo` is อู (`wannee`, `doo`), the chat way, not the textbook way.
- `r` and `l` swap, and the second consonant of a cluster is often dropped (`lok` โรค, `pai` ปลาย).
- Words are often run together with no spaces.

These are the user's own examples. All but the three marked as slips must come out as the first candidate.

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

## Parts

```
crates/core     the product: sounds, lexicon, decoder, session. No I/O, no dependencies.
crates/lexgen   builds data/lexicon.bin from data/sources, and makes those snapshots
crates/cli      `kunchai`: decode, interactive line mode, evaluation run
crates/ffi      C ABI over the core, and the host that reads files for it
fcitx5/         the fcitx5 addon: one C++ file over crates/ffi, its tests, its .conf files
data/           snapshots, their licences, and the evaluation set's inputs
eval/           the evaluation set
ops/            install and uninstall on this machine
```

## Sounds (`core::phon`)

A syllable is onset, glide, vowel, length, coda, packed in 16 bits as `Syl`. 21 onsets, 4 glides (none, r, l, w), 12 vowels (9 with a length contrast and 3 diphthongs), 9 codas. There is no tone. Loan finals fold: s and ch to `T`, l and r to `N`, f to `P`. `Syl` displays as broad IPA (`kʰon`).

## Thai spelling to sound (`core::thai`)

Three pure functions, all returning `Syl` sequences.

- `parse_ipa(ipa)` reads the IPA Wiktionary gives for a Thai word (`/ʔa˨˩.naː˧.kʰot̚˦˥/`), ignoring tone. It must read every IPA string in `data/sources/wiktionary.tsv`, apart from a listed handful with stated reasons.
- `read_respelling(text)` reads Wiktionary's hyphenated phonemic respelling (`อะ-นา-คด`), including its extra notation (mai taikhu with a tone mark to force a short vowel, phinthu for clusters and leading ห, a macron for a forced mid tone, en-dash separators). Gate: it agrees with `parse_ipa` of the same row on at least 99% of rows.
- `g2p(word, k)` reads ordinary spelling by rule and returns the k most likely readings: a memoised search over character positions where each edge is one written syllable, cheapest paths first. It never panics and always terminates, for any string. Gates, measured against the first pronunciation of each English-edition row in `data/sources/wiktionary.tsv`, vowel length ignored: first reading right on at least 88% of words; right within the first 3 on at least 94%; words of one or two syllables at least 96%. The same measurement on the Thai-edition-only rows is reported and gated at 85%.

Rules cannot predict linking syllables (ผลไม้ phon-la-mai, รัฐบาล rat-tha-ban) or unwritten short a (ผลิต pha-lit). `g2p` returns those as costed alternatives; the dictionary settles them.

## Lexicon (`core::lexicon`, `crates/lexgen`, `data/`)

The lexicon is one file, `data/lexicon.bin`, built by `kunchai-lexgen build` from the snapshots in `data/sources/`. It is not committed. The same snapshots give the same bytes.

It holds, for each word: the Thai text, one or more readings (syllables and a penalty), and two counts, `formal` (edited text) and `casual` (chat and social posts). It also holds counts for word pairs, including a sentence boundary on either side. Counts are stored apart, per register; the decoder blends them.

**Where each kind of fact comes from**

| Fact | Source | Licence as stated upstream |
|---|---|---|
| Which strings are words | PyThaiNLP `words_th.txt`, filtered | CC0-1.0 (PyThaiNLP's label) |
| How a word is said | English and Thai Wiktionary via kaikki.org; Volubilis for words neither has | CC BY-SA 4.0 |
| How a word is said, when no dictionary has it | composition from dictionary words, then `core::thai::g2p` | ours |
| Formal counts and pair counts | Thai National Corpus lists mirrored by PyThaiNLP (`tnc_freq.txt`, TNC 2017 bigrams) | CC0-1.0 (PyThaiNLP's label; origin is Chulalongkorn University) |
| Casual counts and pair counts | VISTEC-TP-TH-2021, counted from its hand-segmented tweets | CC BY-SA 3.0 |
| Province and country names | thai-province-data; PyThaiNLP country list | MIT; CC0-1.0 |
| Words and readings the sources lack | `data/sources/extra.tsv`, written by hand | CC BY-SA 4.0 |

**Rules for the build**

- A word enters the lexicon only if it has at least one reading. Words are Thai script only: no spaces, digits, dots or Latin letters; `ๆ` is not part of a word.
- Dictionary words keep exactly the dictionary's readings, bound forms and compound-only forms removed. A dictionary reading has penalty 0.
- A word no dictionary has is read by composition from shorter dictionary words when it splits cleanly into them, except that a string that reads as one written syllable is never split. Otherwise it is read by `g2p`: the first reading, plus only those alternatives that add or drop an open short-a syllable, each with its cost difference as penalty. The cheaper of composition and rules wins.
- Formal counts are taken only for words in the lexicon: the Thai National Corpus list has tokeniser fragments and misspellings.
- Pair counts below a threshold are dropped. The threshold is chosen so the file stays under 12 MB, and is recorded in `data/SOURCES.md`.
- Profane words stay in. They are words the user types.

**Licence.** Code is MIT. Everything under `data/` and the built `lexicon.bin` are CC BY-SA 4.0, as a separate work the programs load as bytes at run time; `data/LICENSE` and `data/ATTRIBUTION.md` say so and name every source. `data/SOURCES.md` lists each snapshot file with its origin URL, the date taken, the SHA-256 of the upstream file, its licence, and the command that made it. Raw upstream files are never committed; they live in `data/raw/`, which is ignored.

**File format.** Owned by `core::lexicon`. It starts with a magic number and a version; `Lexicon::from_bytes` refuses anything else and never panics on bad bytes. Loading the full lexicon takes under 150 ms.

## Typed Latin to sound (`core::latin`)

A table of spellings people use for each sound, with a cost for each, turns a stretch of Latin letters into the syllables it could spell. It is the starting table in the research note (`romanization.report.md`, section 1) with these settled points:

- Aspiration: bare `k p t` read as either sound at no cost difference worth ranking on; `kh ph th` aspirated only; `g bp dt` unaspirated only. `j` is จ, `ch` is ช/ฉ or จ.
- `r` prefers ร and `l` prefers ล; crossing costs a little. A cluster's second consonant may be missing at a cost.
- Vowel length is a soft cost, not free: a doubled or marked vowel (`ee oo aa ar`) prefers long, a single letter mildly prefers short.
- `ee` is อี, `oo` is อู. `u` is also short a in a closed syllable (`krub`, `gun`). `or` and `er` and `ur` are vowels (ออ, เออ), with `or` for เออ allowed at a higher cost.
- Finals collapse: `k g` → K; `t d s j ch th` → T; `p b f` → P; `n l r` → N.
- A consonant can serve as both the end of one syllable and the start of the next (`wanee` for วันนี้, `yangai` for ยังไง), at a cost.
- `'` in the buffer forces a syllable boundary.
- Input is case-insensitive.

## Decoder (`core::decode`, `core::engine`, `core::memory`)

`Engine::convert(latin, left)` returns a `Conversion`: readings of the whole buffer (`full`), and one-word readings of its leading part (`prefix`).

- A reading is a path of lexicon words whose sounds the buffer can spell. Its cost is the sum, over its words, of the word's cost given the word before it (from blended formal and casual counts, with pair counts when the pair was seen and the word's own count otherwise), plus the spelling cost of each syllable, plus the reading's penalty, plus a fixed cost per word so that one long word beats the same sounds split into fragments.
- The word before the first word is `left.last_word`; with `left.at_start` it is the sentence boundary. The end of the buffer is weakly scored as a sentence end, so that ไหม beats ไม่ at the end.
- `full` holds up to 5 distinct texts, best first. `prefix` holds up to 12 one-word readings of the buffer's start that are not already in `full`: first the words that begin a reading of the whole buffer, ordered by the cost of the best such reading at the length the word is read at (so the first word of the best reading leads), then the words that begin none, ordered by their own cost.
- If no path covers the whole buffer, `full` is empty.
- All weights are fields of one `Weights` struct with defaults, so they can be tuned against `eval/`.
- `learn(latin, picked)` records, for each word of the pick, that this spelling meant this word. A remembered spelling gets a bonus when it is seen again, enough to move a word the user picked twice to first place. Memory is exported and imported as plain text lines; the host stores it. Memory never adds a word the buffer cannot spell.
- Speed: converting a 40-letter buffer takes under 15 ms in a release build on this machine; a 12-letter buffer under 3 ms.

The engine does not repair slips in this version.

## Session (`core::session`)

Key in, state out. One `Session` per text field; the engine is passed in with each key, so many sessions share one.

`handle_key(key, engine)` returns whether the key was consumed and any text to commit. If it returns text and "not consumed", the host commits the text and then lets the key through. `view()` gives the preedit text, the current page of candidates, the highlighted row, and whether there are pages before and after.

**Display.** The preedit is the Latin as typed. The candidate list is: the `full` readings (at most 5 if the best is one word, at most 3 otherwise), then `prefix` readings, with the raw Latin as the last row of the first page and the rest of the readings on later pages. Page size is 6. If there are no readings at all, the raw Latin is the only row. The first row is highlighted.

**Keys while composing**

| Key | Effect |
|---|---|
| a–z, A–Z | Append, up to 64 letters; further letters are swallowed. |
| `'` | Append: a forced syllable boundary. |
| Space | Commit the highlighted row. No space is added. |
| Enter | Commit the highlighted row. No newline is sent. |
| Shift+Enter | Commit the Latin as typed. |
| 1–6 | Commit that row of the page. A digit with no row is swallowed. |
| Backspace | Delete the last letter. Deleting the only letter ends composing. |
| Escape | Discard the buffer. |
| Down, Tab / Up, Shift+Tab | Move the highlight, turning the page at its ends. |
| PageDown / PageUp | Next / previous page. |
| Left, Right, Home, End, Delete | Swallowed. |
| Any other printable character | Commit the highlighted row, then let the key through. |
| A key with Ctrl, Alt or Super | Not consumed; the buffer stays. |

Committing a row that uses only part of the buffer commits it and keeps composing the rest, with that word as the left context. After every commit the engine is told (`learn`) and the last committed word becomes the left context for the next buffer.

**Keys while not composing.** A letter starts a buffer. Every other key is not consumed, so Space types a space and digits type digits. Space keeps the left context; any other key that passes through clears it.

**Reset.** `reset()` discards the buffer and the left context and commits nothing. The host calls it on focus loss, on a client reset, and when the input method is switched away.

## fcitx5 addon (`fcitx5/`, `crates/ffi`)

- One C++ file subclassing `fcitx::InputMethodEngineV2`, exported with `FCITX_ADDON_FACTORY_V2(kunchai, ...)`, needing fcitx5 5.1.12 or later. It maps fcitx keys to session keys and renders the session's view; it holds no input logic.
- `crates/ffi` is a Rust static library with a hand-written C header. It is the only crate with `unsafe`. Every entry point catches panics and checks pointers; a panic disables that session and never unwinds into fcitx.
- The host side of file access lives in `crates/ffi`: it finds `lexicon.bin` (`$KUNCHAI_LEXICON`, then `kunchai/lexicon.bin` under `$XDG_DATA_HOME` and each of `$XDG_DATA_DIRS`) and keeps the user's memory in `$XDG_DATA_HOME/kunchai/memory.tsv`, written atomically and only when it changed. If the lexicon cannot be loaded, the input method still loads, logs why once, and offers only the raw Latin.
- The preedit is shown in the application when it supports that, otherwise in the popup, and is flagged so that neither fcitx nor a Qt client commits it on focus loss.
- Focus loss, client reset and switching input method all call `reset()`. The addon never commits from `deactivate`: on Wayland that text lands in the next window.
- When not composing, compose-key sequences keep working: the addon passes keys through fcitx's compose handling as the keyboard engine does.
- Tests run in-process against the test frontend with no D-Bus and no display, with the capability flags the Wayland frontend sets, and push a commit expectation before the first key that could commit.
- Install is per user and needs no root: the library in `~/.local/lib/fcitx5/`, the `.conf` files in `~/.local/share/fcitx5/addon/` and `inputmethod/` with `Library=` as an absolute path, the lexicon in `~/.local/share/kunchai/`. `ops/install.sh` does this and `ops/uninstall.sh` undoes it. Adding kunchai to the user's input method group is a separate, explicit step through fcitx5's D-Bus controller; nothing edits `~/.config/fcitx5/profile` by hand.

## Command line (`crates/cli`)

- `kunchai decode <latin>...` prints the candidates for one buffer. Words separated by spaces are converted one by one, each with the one before as left context, and joined with spaces.
- `kunchai repl` reads lines and prints the conversion of each.
- `kunchai eval <file>` runs the evaluation set and prints, per tag and overall, how often the expected text is first and how often it is in the first three, then lists the failures.
- `--lexicon <path>` picks the lexicon; the default search is the same as the addon's.

## Evaluation (`eval/`)

`eval/gold.tsv` holds one case per line: typed Latin, expected Thai, tags. It is written independently of the decoder, in this user's spelling style. Tags: `user` (the examples above), `must` (has to pass), `stretch` (slips and hard cases, tracked but not gated), and a kind (`word`, `phrase`, `particle`, `name`).

Gates, checked by a test that builds the real lexicon: every `user` case that is not `stretch` is first; `must` cases are first at least 85% of the time and in the first three at least 95%. The numbers only go up: a change that lowers a gate's measured number by more than half a point says why in its pull request.

## Out of scope for this version

Slip repair, a web front end, Windows and macOS, turning a doubled word into `ๆ`, Thai digits, and learning new words that are not in the lexicon.
