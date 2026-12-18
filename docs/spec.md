# kunchai: what the system has to be

kunchai is a Thai input method. The user types Thai the way it sounds, in Latin letters on a US keyboard, and gets Thai script: `kon` gives คน, `kunmaechop` gives คุณแม่ชอบ. It runs as an fcitx5 input method on Omarchy (Arch Linux, Hyprland, Wayland).

## The user's spelling

The target is casual Thai chat romanization ("karaoke Thai"), as this user writes it:

- No tones, as a rule. A tone can be typed where it is wanted, as a digit after its syllable (`ma4` หมา, `mai2dai2` ไม่ได้; see "Typed Latin to sound"), and nothing needs one: a buffer with no digit gives what it gave before tones could be typed. Vowel length is rarely marked.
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

A syllable is onset, glide, vowel, length, coda, packed in 16 bits as `Syl`. 21 onsets (20 consonants and the empty onset), 4 glides (none, r, l, w), 12 vowels (9 with a length contrast and 3 diphthongs), 9 codas. A `Syl` has no tone: a reading keeps the tone of each syllable beside its syllables (`TonedReading`), and the lexicon stores both. `Tone` names the five tones, with ids 0 mid (สามัญ), 1 low (เอก), 2 falling (โท), 3 high (ตรี) and 4 rising (จัตวา), by how a syllable is said, not by the mark it is written with. The ids are the digits the user types for a tone. `core::thai` works out the tone of each syllable beside it. Loan finals fold: s and ch to `T`, l and r to `N`, f to `P`. `Syl` displays as broad IPA (`kʰon`).

## Thai spelling to sound (`core::thai`)

Three pure functions, all returning `Syl` sequences.

- `parse_ipa(ipa)` reads the IPA Wiktionary gives for a Thai word (`/ʔa˨˩.naː˧.kʰot̚˦˥/`), ignoring tone. It must read every IPA string in `data/sources/wiktionary.tsv`, apart from a listed handful with stated reasons.
- `read_respelling(text)` reads Wiktionary's hyphenated phonemic respelling (`อะ-นา-คด`), including its extra notation (mai taikhu with a tone mark to force a short vowel, phinthu for clusters and leading ห, a macron for a forced mid tone, en-dash separators). Gate: it agrees with `parse_ipa` of the same row on at least 99% of rows.
- `g2p(word, k)` reads ordinary spelling by rule and returns the k most likely readings: a memoised search over character positions where each edge is one written syllable, cheapest paths first. It never panics and always terminates, for any string. Gates, measured against the first pronunciation of each English-edition row in `data/sources/wiktionary.tsv`, vowel length ignored: first reading right on at least 88% of words; right within the first 3 on at least 94%; words of one or two syllables at least 96%. The same measurement on the Thai-edition-only rows is reported and gated at 85%. `crates/core/tests/thai_dictionary.rs` holds the gates tighter, at 99.9, 88.9, 95.2, 96.8 and 89.6: the last four are about one point under what was last measured (89.96, 96.25, 97.84 and 90.67), so a fall shows.

Each has a `_toned` twin that returns the same syllables, or the same readings in the same order, with one tone per syllable: `parse_ipa_toned` gives `Option<Tone>` per syllable from the tone letters (˧ ˨˩ ˥˩ ˦˥ ˩˩˦, and the narrow ˩ ˥ ˩˥; the first of `~` alternatives that differ only in tone); `read_respelling_toned` and `g2p_toned` give a `Tone` per syllable by the rules of the script: the class of the consonant that sets the tone, the tone mark, and whether the syllable is live, dead with a short vowel, or dead with a long one. A silent leading ห or อ, or a respelling's ห with phinthu, sets the class of the sonorant after it. In ordinary spelling a high consonant read with an unwritten a sets the class of a sonorant that opens the next syllable (ขนม kha-nom, rising), and a mid one does too unless that syllable has a short i or u and no tone mark (ตลาด and องุ่น carry, อนุญาต does not). ก็ is falling, in a respelling too. Words said with another tone than they are written with (ไหม, เขา, ฉัน said high; most loan words) are left to the dictionary's IPA. Gates in `crates/core/tests/thai_dictionary.rs`, the percentages one point under what was last measured:

- every IPA string `parse_ipa` reads gives a tone for every syllable (47,432 transcriptions, none excepted);
- respelling tones against IPA tones, on the 47,219 rows with both whose syllables agree: every tone right on 99.996% of words (two misses, both data errors: ฮึย, respelt with no mark but transcribed high, and ก็ตาม, transcribed low though ก็ is said falling); gate 98.99%;
- `g2p_toned`'s first reading against IPA tones, on the 29,119 first rows (as for the `g2p` gates) whose first reading has the IPA's syllables: every tone right on 96.49% of words and 98.38% of syllables; by the IPA's tone mid 99.72%, low 98.38%, falling 95.83%, high 96.12%, rising 99.99%. Gates 95.49, 97.38, and 98.72, 97.38, 94.83, 95.12, 98.99. With vowel length ignored in the match, as the `g2p` gates ignore it, 30,252 rows and 95.66% of words (falling 94.70%, high 94.61%), because a wrong length flips falling and high on an unmarked dead low-class syllable (เพชร read pʰeːt); this figure is printed, not gated. Most misses are loan words (วีซ่า said with a falling last syllable, เมตร high).

Rules cannot predict linking syllables (ผลไม้ phon-la-mai, รัฐบาล rat-tha-ban) or unwritten short a (ผลิต pha-lit). `g2p` returns those as costed alternatives; the dictionary settles them.

## Lexicon (`core::lexicon`, `crates/lexgen`, `data/`)

The lexicon is one file, `data/lexicon.bin`, built by `kunchai-lexgen build` from the snapshots in `data/sources/`. It is not committed. The same snapshots give the same bytes.

It holds, for each word: the Thai text, one or more readings (syllables, one tone for each syllable, and a penalty), and two counts, `formal` (edited text) and `casual` (chat and social posts). It also holds counts for word pairs, including a sentence boundary on either side, and, per register, the number of sentences the pairs were counted from. Counts are stored apart, per register; the decoder blends them.

**Where each kind of fact comes from**

| Fact | Source | Licence as stated upstream |
|---|---|---|
| Which strings are words | PyThaiNLP `words_th.txt`, filtered | CC0-1.0 (PyThaiNLP's label) |
| How a word is said | English and Thai Wiktionary via kaikki.org; Volubilis for words neither has | CC BY-SA 4.0 |
| How a word is said, when no dictionary has it | composition from dictionary words, then `core::thai::g2p` | ours |
| The tone of each syllable of a reading | the best of these that the reading has: tones written by hand in `extra.tsv` for a word no dictionary reads whose spelling says other tones (a loan such as แชท, said high, which the rules read falling); the tone letters of the Wiktionary IPA its syllables were read from (or of a hand-written IPA in `extra.tsv`); a Wiktionary respelling read by the rules of the script; a Volubilis respelling read by the same rules; the tones of the dictionary words a composed reading is made of; the word's own spelling read by rule (`g2p_toned`) | ours for the first; CC BY-SA 4.0 for the next three; ours for the rest |
| Formal counts and pair counts | Thai National Corpus lists mirrored by PyThaiNLP (`tnc_freq.txt`, TNC 2017 bigrams) | CC0-1.0 (PyThaiNLP's label; origin is Chulalongkorn University) |
| Casual counts and pair counts | VISTEC-TP-TH-2021, counted from its hand-segmented tweets | CC BY-SA 3.0 |
| Province and country names | thai-province-data; PyThaiNLP country list | MIT; CC0-1.0 |
| Words and readings the sources lack | `data/sources/extra.tsv`, written by hand. Each row with a hand-written reading says where the reading comes from; a row with none is read like any other word. A row may give the tones a word is said with, one digit for each syllable as they are typed (`tones`), when no dictionary reads the word and its spelling says other tones; they replace the tones of every reading of the word with as many syllables and change nothing else. A row is a word in its own right, not a phrase added to make an evaluation case pass. | CC BY-SA 4.0 |

**Rules for the build**

- The candidates are the words of `words.tsv` and `extra.tsv`. A candidate enters the lexicon only if it has at least one reading. Words are Thai script only: no spaces, digits, dots or Latin letters; `ๆ` is not part of a word.
- Dictionary words keep the dictionary's readings, bound forms and compound-only forms removed, at penalty 0. Two exceptions. A reading that only says the word's letters by name (พบ as พอ-บอ) has a penalty large enough that it never beats an ordinary word. A Volubilis respelling that cannot be the word's is not used: its onsets do not fit the word's letters in order; or it is a rule reading cut short at the start or at the end, including a last syllable that lost its final consonant; or it has two or more syllables fewer than every rule reading.
- A candidate that no dictionary reads is dropped, not read by rule, when it is an abbreviation that lost its dots (the word list also has it with dots) or when every Wiktionary row for it is a bound form. A word listed in `extra.tsv` is never dropped this way.
- A word no dictionary has is read by composition from shorter dictionary words when it splits cleanly into them, except that a string that reads as one written syllable is never split. Otherwise it is read by `g2p`: the first reading, plus only those alternatives that add or drop an open short-a syllable, each with its cost difference as penalty. The cheaper of composition and rules wins, except that a split whose every piece has three or more characters is taken over rules however many pieces it has; its rule readings that only add open short-a syllables to a composed reading are kept after the composed ones (the linking syllable of ราช in เสด็จพระราชดำเนิน). A word read only by its letters' names is never a piece.
- Every reading has one tone for each syllable, from the first source in the table's order that gives one for every syllable. Two pronunciations of a word that differ only in tone are two readings (เขา said rising and, in speech, high). A reading that has the syllables and the tones of another reading of its word is merged with it, at the lower penalty. The build prints how many readings took their tones from each source. On 2026-12-18, of 79,021 readings: tones written by hand in `extra.tsv` 24; Wiktionary IPA 22,715; `extra.tsv` IPA 21; a Wiktionary respelling by rule 261; a Volubilis respelling by rule 11,357; the words it is composed from 18,860; its spelling by rule 25,783; none without a source. The 24 are loans from English that no dictionary has, among the 260 commonest words without a Wiktionary IPA: their letters say mid, low or falling where they are said high (ไลฟ์, แชท, แอพ, โพส, ...). 465 readings say the syllables of another reading of their word with other tones. A Volubilis respelling comes before the spelling rules because, on the words that also have a Wiktionary IPA, its tones agree with the IPA for 99.1% of them (14,328 of 14,463) and the rules' for 97.2% (13,578 of 13,966).
- Formal and casual counts are taken only for candidates: the corpus lists have tokeniser fragments, misspellings and one-off strings from single posts. The count snapshots keep only candidates, with every other word's tokens as one sum so the totals stay right, and record which candidates they were made for. The build warns, and the lexgen tests fail, when `words.tsv` or `extra.tsv` has changed since.
- Pair counts below a threshold are dropped: 5 for formal pairs, 2 for casual ones, recorded in `data/SOURCES.md`. The built file stays under 12 MB. `data/sources/` stays under 40 MB, and each file in it under 20 MB (`crates/lexgen/tests/snapshots.rs` says why).
- Profane words stay in. They are words the user types.

**Licence.** Code is MIT. Everything under `data/` and the built `lexicon.bin` are CC BY-SA 4.0, as a separate work the programs load as bytes at run time; `data/LICENSE` and `data/ATTRIBUTION.md` say so and name every source. `data/SOURCES.md` lists each snapshot file with its origin URL, the date taken, the SHA-256 of the upstream file, its licence, and the command that made it, or says the file was written by hand. Raw upstream files are never committed; they live in `data/raw/`, which is ignored.

**File format.** Owned by `core::lexicon`. It starts with a magic number and a version, now 2; `Lexicon::from_bytes` refuses anything else and never panics on bad bytes. Version 2 added one byte for each syllable of each reading, its tone. A version 1 file has no tones and none can be made up when it is read, so it is refused, and the error says what to do: build the lexicon again with `kunchai-lexgen build`, or install again with `ops/install.sh`. With the tones left out, a version 2 lexicon holds exactly what version 1 built from the same snapshots held: the same words, the same syllables and penalties in the same order, the same counts. The file grew from 4,697,704 to 4,947,151 bytes. Loading the full lexicon takes under 150 ms (about 23 ms measured, as before).

## Typed Latin to sound (`core::latin`)

A table of spellings people use for each sound, with a cost for each, turns a stretch of Latin letters into the syllables it could spell. Its settled points:

- Aspiration: bare `k p t` read as either sound at no cost difference worth ranking on; `kh ph th` aspirated only; `g bp dt` unaspirated only. `j` is จ, `ch` is ช/ฉ or จ.
- `r` prefers ร and `l` prefers ล; crossing costs a little. A cluster's second consonant may be missing at a cost.
- Vowel length is a soft cost, not free: a doubled or marked vowel (`ee oo aa ar`) prefers long, a single letter mildly prefers short.
- `ee` is อี, `oo` is อู. `u` is also short a in a closed syllable (`krub`, `gun`). `or` and `er` and `ur` are vowels (ออ, เออ), with `or` for เออ allowed at a higher cost.
- Finals collapse: `k g` → K; `t d s j ch th` → T; `p b f` → P; `n l r` → N.
- A consonant can serve as both the end of one syllable and the start of the next (`wanee` for วันนี้, `yangai` for ยังไง), at a cost.
- `'` in the buffer forces a syllable boundary (`mangai` มาไง, `man'gai` มันใกล้).
- A digit `0` to `4` right after a letter is the tone the syllable that ends there is said with: 0 mid (สามัญ), 1 low (เอก), 2 falling (โท), 3 high (ตรี), 4 rising (จัตวา). `ma0` มา, `ma4` หมา, `mai2dai2` ไม่ได้, `ka2` ค่ะ, `ka3` คะ. `ma3` gives the words said high: มะ, the chat question particle (ได้มะ), then ม้า, because in chat มะ is the commoner; `maa3` gives ม้า first. It is the tone as said, not the mark as written: ค่ะ is written with mai ek and said falling, so it is `ka2`. A tone digit ends a syllable as `'` does: no syllable runs across it, and a final consonant is not shared across it. So a spelling that writes a shared final once (`sawadee`, `wanee`) is typed with tones with that final written out: `sa1wat1dee0` สวัสดี, `wan0nee3` วันนี้; `sa1wa1dee0` reads สวะ-ดี. A syllable that ends anywhere else has no typed tone. Tones are optional, one at a time: `maidai2` gives the tone of the last syllable only.
- A buffer is letters, apostrophes and tone digits, 64 characters at most, digits counted. A digit that is not right after a letter (the first character, after an apostrophe, after another digit) and the digits 5 to 9 are not part of a buffer: `Buffer::parse` refuses the string, and a session never puts one in.
- Input is case-insensitive.

## Decoder (`core::decode`, `core::engine`, `core::memory`)

`Engine::convert(latin, left)` returns a `Conversion`: readings of the whole buffer (`full`), one-word readings of its leading part (`prefix`), and completions (`completions`).

- A reading is a path of lexicon words whose sounds the buffer can spell. Its cost is the sum, over its words, of the word's cost given the word before it (from blended formal and casual counts, with pair counts when the pair was seen and the word's own count otherwise), plus the spelling cost of each syllable, plus the reading's penalty, plus a fixed cost per word so that one long word beats the same sounds split into fragments.
- The word before the first word is `left.last_word`; with `left.at_start` it is the sentence boundary. No host sets `at_start` yet: a host cannot tell that a field is at the start of a sentence. The end of the buffer is weakly scored as a sentence end, so that after another word ไหม beats ไม่ at the end.
- `full` holds up to 5 distinct texts, best first. `prefix` holds up to 12 one-word readings of the buffer's start that are not already in `full`: first the words that begin a reading of the whole buffer, ordered by the cost of the best such reading at the length the word is read at (so the first word of the best reading leads, at the length that reading gives it), then the words that begin none, ordered by their own cost. Any other word offered at two lengths that differ by one trailing `h` or `r`, both leaving a readable rest, is offered at the shorter, so that the letter starts the next word.
- If no path covers the whole buffer, `full` is empty.
- **Typed tones.** A word costs `Weights::tone_cost` (7.0) more for each of its syllables that has a digit typed after it and is said with another tone. Nothing is added for a syllable with no digit or with the digit of its tone. A word with several readings over the same letters is read the cheapest way, the tone cost counted, so of เขา's two readings `kao4` takes the rising one. A word that contradicts a typed tone stays in the list, behind the words that agree unless it is likelier by more than the cost: a tone typed wrong still finds the word. The cost is finite, so it does not promise that order: a word more than about 1,100 times likelier (7 nats) than one that agrees stays ahead of it, as a whole row or as the first word of one (see "Known limits"). A tone no word has for those letters costs every word the same, so the order is the one an apostrophe there would give. `tone_cost` infinite drops the words that contradict. "Contradicts" means the same everywhere below: the word's cheapest reading over its letters, the tone cost counted, says a syllable with another tone than the digit after it.
- **Without digits nothing changed.** For a buffer with no digit, and every memory, `full`, `prefix` and `completions` are what the version before tones gives: the same texts in the same order over the same letters at the same costs. The tone cost is added only where a digit was typed, and the lexicon with its tones left out is the lexicon as it was. `crates/core/tests/decode_invariants.rs` holds this on a made-up lexicon against the same lexicon without tones, through picks and the memory they leave; `crates/core/tests/decode_tones.rs` holds what a digit does. It was also checked once against the earlier build itself, both in one process on the real lexicons: 30,118 buffers (every piece of the evaluation set whole, cut short by one to four letters, and with capitals and an apostrophe put in; 3,000 pairs of pieces joined; every buffer of one to three letters), each after three left contexts, with an empty memory, again after 5,970 picks taught to both, and again with that memory loaded from its file; every conversion, cost, explanation and memory line was the same.
- A **completion** is a reading of the whole buffer whose last word is a lexicon word the user has not finished typing. The words before it are whole words, as in `full`. The letters given to the last word spell zero or more of its first syllables in full, and the letters left (possibly none) are a proper beginning of a spelling the table accepts for its next syllable; at least one of its syllables is not typed in full. Letters that spell a syllable in full do not begin it, even where the table has a longer spelling of it (`nee` spells นี่ and does not begin it as `neeh` would), and a word that its letters spell to its end is a reading of them, never a completion. `sawasd` is สวัสดี (`sawat` and the `d` of `dee`), `kobk` is ขอบคุณ, `kunmaecho` is คุณ แม่ ชอบ.
- The letters left for the syllable begun hold no tone digit, since a digit ends a syllable: a buffer that ends in a digit completes only words whose syllables before the cut are all typed in full (`ma4` offers หมาป่า), and the syllables typed in full obey their digits like those of any word, at the same cost.
- A completion's cost is in the same nats as a reading's: the path's cost, with the completed word costing its count given the word before it, the weighted spelling cost of the syllables typed in full and of the first consonants of the one begun, its reading's penalty and the cost per word, plus `Weights::complete_cost` (4.0) once and `Weights::complete_syllable_cost` (1.25) for each syllable not typed in full. The sentence end is scored as for a reading. Either weight infinite turns completions off.
- `completions` holds up to 5 texts, cheapest first (except that a completion picked twice there is moved to the front, see below), none repeating a text of `full` or `prefix`, at most one for each completed word (the same word after other first words is left out), each using the whole buffer. Its limits: the completed word has at least 2 of its letters typed (one letter, alone or after a word, is never completed); the letters left over are at most 6 and hold no apostrophe; from each starting letter at most 24 completed words enter the search, the cheapest on their own, and any word the user's memory holds for those letters besides; below each node of the sound index only the 4 likeliest words are kept, worked out when the lexicon is loaded.
- Completions are searched with the readings, but end at a search node of their own, so `full` and `prefix` are exactly what they would be without them, for every buffer and every memory (`crates/core/tests/decode_invariants.rs` checks this with completions turned off). For every memory an earlier version can write, they are also exactly what that version gives. A memory that holds a completion's entry (see below) is the one difference: after the entry's word before, this version still puts the favourite for those letters first, and earlier versions do not.
- All weights are fields of one `Weights` struct with defaults, so they can be tuned against `eval/`.
- `learn(latin, left, picked, over)` is called when the user deliberately picks a row that is not the first, a completion included. `latin` is the whole buffer, `left` the context it was converted with, and `over` the first row offered. To the memory a word is its letters, its text and the word before it (for the first word of a pick, the word in `left`; any word, when none is known). The engine remembers the words of `picked` that `over` does not have on the same letters, and forgets, in the same context, the words of `over` that `picked` replaced on the letters `picked` covers.
- The remembered words are made cheaper, each by a bounded amount (16 nats at most). A first pick of new words while `over` still leads moves them half way. What that promises:
  - A row that covers the whole buffer is first after at most two picks, unless it was picked after a word and trails by more than the 16-nat limit.
  - On a memory with no earlier pick for those letters, a first pick leaves first, for that buffer, either the old first row or the row picked, never a third text.
  - A word picked from the start of the buffer is a choice for its own letters, not for the whole buffer: it is lifted no more than it takes to lead the one-word readings of those letters, so it leads the buffer it came from only if that was enough. After a word this holds for its first pick there; picked there again, it is lifted until it leads. A start word that no reading of the whole buffer begins with is remembered but not lifted.
  - A buffer whose letters hold no remembered spelling ranks exactly as before. With no `over`, the engine compares `picked` with its own first row, and a row that already leads teaches nothing.
  - Of a completion only the word it completes is remembered, under the letters typed of it, after the word before it (the word before it in the row, or for the first word the word in `left`; with no word known, the entry is for no word known). Its letters do not spell its word to its end; that is what tells such an entry from the entry of a reading. The words before it in the row are not remembered: they spell their letters in full, so an entry for one would change the readings of those letters in every buffer.
  - Picked once, a completion is lifted the whole way at once, until it leads the other completions of that buffer after that word by `Weights::memory_margin`; the half-way rule above is not used for it, because it leads only the completions. A reading that spells every letter stays first. When none does, the completions lead, so the picked one is then the first row. The lift is all on the completed word and stops at the memory's limit of 16 nats, so a completion of several words whose earlier words are far less likely than another completion's may stay behind it: about 1 in 100 of the several-word completions offered for the evaluation set's pieces.
  - A completion picked over a reading that spells every letter does not replace it: that reading's entries are kept, so a favourite stays the favourite.
  - Picked twice for the same letters after the same word, the completion is the first row even when a reading spells every letter (`Conversion::completion_first`), and the reading that led is the second row. This holds only where the completed word follows that same word (or, picked with no word known, where it is the first word of a buffer with no word known before it): not after another word, so not where the same letters end a longer buffer after a different word. Only an entry whose letters do not spell its word to its end does this; a reading picked twice never puts a completion first.
  - A row picked over a completion put first that way is learned even if it leads by cost, so the completion's entry there is forgotten and that row is first again.
  - A completion that already leads the other completions is still counted when picked.
  - The memory's lines are as before. An entry whose letters only begin its word is read by earlier versions: they make cheaper only words those letters spell in full, so it lifts nothing there, but they count it as a pick after its word, and after that word they no longer put the favourite for those letters first. This version does not count it so. An entry written before completions means what it meant: its letters spell its word in full, so it never puts a completion first.
- Memory and typed tones. An entry's letters are the letters typed without their tone digits, so the file and what its lines mean are unchanged and a file written before tones loads as it is. A word picked at `kao4` is remembered for `kao`, so it moves at `kao` typed without a digit exactly as a pick at `kao` would: up after one pick, and to the first row after two (ขาว picked twice at `kao4` leads `kao`). Where a tone is typed, a remembered word that contradicts it gets no help from the memory there: it is not made cheaper, it is not the favourite put first, and a completion of it picked twice is not moved to the front. Picking a row that has a word contradicting a typed tone teaches nothing: the memory has no place for "these letters with this tone", and learning it for the letters alone would undo the tone the next time it is typed.
- Memory holds words, never phrases. It is exported and imported as plain text lines of six fields; lines of another shape are skipped. The host stores it. Memory never adds a word the buffer cannot spell.
- Speed: converting a 40-letter buffer takes under 15 ms in a release build on this machine; a 12-letter buffer under 3 ms. The test that holds this (`crates/core/tests/decode_speed.rs`) runs on a made-up lexicon of the real one's size, and holds buffers that end inside a word, so that the last word is completed, to the same limits. The same test holds the median at 12 letters under 0.6 ms, at 40 letters under 2.5 ms and at 2 to 4 letters under 0.2 ms, about four times what it measures, so that a large slowdown of the ordinary keystroke fails it. It holds buffers with a tone digit after every syllable to the limits of the same count of letters, and 64 characters with digits under 15 ms; they convert faster than the letters alone (40 letters: 0.37 ms at the median with digits, 0.68 ms without), because a digit fixes where a syllable ends. A buffer without digits costs a little more than before tones: on the real lexicons, the old and the new engine timed in turn in one process, the evaluation set's pieces took 157 to 169 µs each against 154 to 165 µs (about 2% more), and 7,803 keystrokes 106 to 113 µs each against 103 to 107 µs (2% to 7% more over nine rounds, two rounds disturbed by other work left out). On the real lexicon on 2026-12-18, typing 30 phrases key by key (413 keys) took 112 µs a key at the median and 0.48 ms at worst with completions (39 µs and 0.23 ms without); buffers of one or two letters, 26 µs at the median against under 1 µs; 141 buffers of 64 letters built to match as much as they can, typed key by key, took up to 4.7 ms a key, against 4.6 ms without completions.

The engine does not repair slips in this version.

## Session (`core::session`)

Key in, state out. One `Session` per text field; the engine is passed in with each key, so many sessions share one.

`handle_key(key, engine)` returns whether the key was consumed and any text to commit. A key that ends a composition and types a character comes back consumed, with the character at the end of the text, so the two reach the application as one string and cannot change order. A host must still handle text with "not consumed" by committing the text and then letting the key through, but the session does not ask for it. `view()` gives the preedit text, the current page of candidates, the highlighted row, and whether there are pages before and after.

**Display.** The preedit is the buffer as typed, tone digits included. The candidate list is: the readings of the whole buffer, which are the `full` readings and the completions merged by cost, except that the first `full` reading, when there is one, is always the first row (a completion picked there twice comes before it, and that reading is then the second row); at most 5 of them if the first row is one word, at most 3 otherwise, and at most 3 when no reading spells every letter, so that the start words keep two rows of the first page; then the `prefix` readings; then the readings of the whole buffer that cut left out. A `full` reading that the first page would show without completions and that completions push off it does not go there: it comes straight after the first page, before the rest of the `prefix` readings, so it is at most one page away. When no reading spells every letter, the completions lead. The raw Latin is the last row of the first page and the rest of the readings are on later pages. Every reading the engine returns is on some row. One function, `session::rows`, makes this order; the session and the completion measure both use it. Page size is 6. If there are no readings at all, the raw Latin is the only row. The first row is highlighted. The highlight wraps: up from the first row goes to the last row of the last page, and down from the last row goes to the first.

**Keys while composing**

| Key | Effect |
|---|---|
| a–z, A–Z | Append, up to 64 characters (tone digits count); further letters are swallowed. |
| `'` | Append: a forced syllable boundary. |
| 0–4 while typing, right after a letter | Append: the tone of the syllable that ends there. At 64 characters it is swallowed. |
| 1–6 while choosing | Commit that row of the page. A digit with no row is swallowed. |
| Any other digit (while typing: 5–9, and 0–4 not right after a letter; while choosing: 0 and 7–9) | As any other printable character, below. |
| Space | Commit the highlighted row. No space is added. |
| Enter | Commit the highlighted row. No newline is sent. |
| Shift+Enter (main or keypad Enter) | Commit the Latin as typed. |
| Backspace | Delete the last character: a letter, an apostrophe or a tone digit. Deleting the only letter ends composing. |
| Escape | Discard the buffer. |
| Down, Tab / Up, Shift+Tab | Move the highlight, turning the page at its ends and wrapping at the ends of the list. From here the session is choosing. |
| PageDown / PageUp | Next / previous page. From here the session is choosing, also when there is no page to turn to. |
| Left, Right, Home, End, Delete | Swallowed. |
| Any other printable character | Commit the highlighted row, then the first row of whatever is left, then the character itself, as one commit. The key is consumed. |
| A key with Ctrl, Alt, Super, Hyper or Meta held | Not consumed; the buffer stays. Shift, Caps Lock, Num Lock and AltGr only choose the character, and the key is handled as that character. |
| A key that types nothing and is not named above (F1, a bare modifier) | Not consumed; the buffer stays. |

**Typing and choosing.** While composing, a session is in one of two states. It is *typing* from the first letter until a key moves the highlight (Down, Up, Tab, Shift+Tab, PageDown, PageUp). It is then *choosing* until the buffer changes: a letter, an apostrophe, Backspace, or a commit that leaves part of the buffer all put it back to typing, with the highlight on the first row again. The states differ only in what a digit does. While typing, a digit is a tone if it can be one and otherwise ends the buffer like punctuation; it never picks a row. While choosing, the digits 1 to 6 pick rows. So a row is picked by moving the highlight first: Down then `2` commits the second row, and Down then Space commits it too. Space, Enter and a click on a row commit in either state. Before tones, a digit picked a row at once; that habit has to change, and `kon2` now types a tone where it used to commit the second row.

Committing a row that uses only part of the buffer commits it and keeps composing the rest, with that word as the left context. The row takes the tone digits and apostrophes after its letters with it, so what is left starts with a letter: at `krai1kin`, committing ใคร leaves `kin`. After a commit of Thai text the last committed word becomes the left context for the next buffer. Committing the raw Latin, or a commit ended by a printable character, clears the left context.

**Learning.** When the user commits a row other than the first (a click, or moving the highlight and then committing with a digit, Space or Enter), the engine is told with `learn`, with the buffer as typed, digits and all. Accepting the first row, committing the raw Latin, and the rows committed after the chosen one when a printable character ends the buffer teach nothing. Nor does a row that contradicts a tone typed in the buffer (see the decoder's "Memory and typed tones").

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
- Tests run in-process against the test frontend with no D-Bus and no display, with the capability flags the Wayland frontend sets, and push a commit expectation before the first key that could commit.
- Install is per user and needs no root: the library in `~/.local/lib/fcitx5/`, the `.conf` files in `~/.local/share/fcitx5/addon/` and `inputmethod/` with `Library=` as an absolute path, the lexicon in `~/.local/share/kunchai/`. `ops/install.sh` does this and `ops/uninstall.sh` undoes it, leaving the user's memory file and any `memory.tsv.unreadable-*` beside it. The install builds the lexicon again unless `--skip-lexicon` is given, and `--build-dir <dir>` keeps every build product outside the checkout. `ops/test-install.sh` checks both scripts against a fake home. Adding kunchai to the user's input method group is a separate, explicit step through fcitx5's D-Bus controller (`ops/enable.sh`, which shows the change and asks first); nothing edits `~/.config/fcitx5/profile` by hand. Uninstalling does not take kunchai out of the group; `ops/disable.sh` does, the same way, and is run first. Omarchy's own input method menu cannot add kunchai, and `fcitx5-configtool` is not installed there.

## Command line (`crates/cli`)

- `kunchai decode <latin>...` prints the candidates for one buffer: `full`, then `complete`, then `prefix` rows. Words separated by spaces are converted one by one, each with the one before as left context, and joined with spaces (each joined piece is its first `full` reading, as in `eval`).
- `kunchai repl` reads lines and prints the conversion of each.
- `kunchai eval <file>` runs the evaluation set and prints, per tag and overall, how often the expected text is first and how often it is in the first three, then lists the failures. `--gate` exits 1 with a `CAUSE:` line when a gate is not met. `--half tune|held` runs only the tuning half (even line numbers) or the held-out half (odd). `--completions` adds the completion measure below, and `--tones` the tone measure (it needs the real engine, not `--toy`).
- `kunchai explain <latin> [<thai>]` takes the best reading's cost apart word by word, with the cost of `<thai>` beside it. Each syllable is shown with its tone's digit, and a word that contradicts a typed tone shows what that cost.
- A piece given to `decode`, `repl` or `eval` may hold tone digits where a buffer may (`mai2dai2`); a piece that is not a buffer is kept as typed and not given to the engine.
- `--lexicon <path>` picks the lexicon. Otherwise the addon's own search is used (one function in `crates/ffi`), then `data/lexicon.bin` under the current directory. So after an install, a command without `--lexicon` uses the installed lexicon. `--toy` uses the dozen-word test engine and no lexicon. `--weight name=value` changes one field of the decoder's `Weights` for the run.
- Every command converts a line as a session would: the first piece with no word known before it, each later piece after the last word of the piece before. The command line does not load the user's memory, so after picks it can rank differently from the input method.

## Evaluation (`eval/`)

`eval/gold.tsv` holds one case per line: typed Latin, expected Thai, tags. It is written independently of the decoder, in this user's spelling style; `eval/README.md` names the three cases written after seeing decoder output. Tags: `user` (the examples above), `must` (has to pass), `stretch` (slips and hard cases, tracked but not gated), and a kind (`word`, `phrase`, `particle`, `name`).

Gates, checked by a test that builds the real lexicon from `data/sources` (`crates/cli/tests/gates_real.rs`): every `user` case is first, apart from the ones listed under "Not met yet" above; `must` cases are first at least 85% of the time and in the first three at least 95%. The test also holds each `must` number one point under its last measurement, so a fall of more than a point fails it. A change that lowers one by more than half a point says why in its pull request.

Measured on 2026-12-18 over 1,270 cases: `user` 13 of 17 first and 15 in the first three; `must` 1,054 of 1,110 first (95.0%) and 1,107 in the first three (99.7%). Over every case, the 143 `stretch` ones included: 1,146 first (90.2%) and 1,249 in the first three (98.3%). These rank over `full`, which completions do not change.

**Completion measure** (`kunchai eval --completions`, `eval::measure_completions`). Every one-piece case whose text is the first `full` reading of its Latin is typed one, two and three letters short (a cut that leaves fewer than 3 letters is skipped), and its text is looked for among the rows a session shows (`session::rows`). Also counted: the cases whose text is in the first three rows, piece by piece, without completions and not with them; this must be 0. That count looks only at each case's own text, so the measure also counts every `full` reading that completions move down: over every piece of every case typed in full, and over every buffer of two and three letters, a to z. Measured on 2026-12-18 with the default weights:

| Typed | Cases | First row | First 3 rows | First page |
|---|---|---|---|---|
| one letter short, with completions | 967 | 94 (9.7%) | 659 (68.1%) | 710 (73.4%) |
| one letter short, without | 967 | 71 (7.3%) | 78 (8.1%) | 80 (8.3%) |
| two letters short, with completions | 842 | 185 (22.0%) | 475 (56.4%) | 505 (60.0%) |
| two letters short, without | 842 | 0 | 0 | 0 |
| three letters short, with completions | 723 | 62 (8.6%) | 203 (28.1%) | 245 (33.9%) |
| three letters short, without | 723 | 0 | 0 | 0 |

No case's own text left the first three rows. Of the `full` readings in the first three rows without completions, completions push out 194 of 4,010 (4.8%) over the gold pieces typed in full and 1,190 of 11,338 (10.5%) over the 18,252 buffers of two and three letters; of those on the first page, 473 of 5,830 and 2,287 of 17,064 leave it, all of them for the second page. The first row is rare because a reading that spells every letter stays first: one letter short, most buffers still have one.

`crates/cli/tests/gates_real.rs` holds the nine "with completions" percentages one point under these, the count of cases pushed out at 0, the two shares of readings pushed out of the first three rows one point over these, and none pushed past the second page. The two completion weights were set on these numbers. Cheaper completions put more cut cases in the first three rows but push out more readings: at `complete_cost` 3.0, one letter short, 74.9% of the cases are in the first three rows, but 7.3% of the gold pieces' readings and 15.4% of the short buffers' leave them, and common words such as กี่ for `ki` and ม้า for `ma` among them; at 3.0 with `complete_syllable_cost` 1.0, `chayen` ชาเย็น leaves the first three rows (by ใช้เอง). At 4.0 and 1.25 the common words pushed out of the first three rows of the short buffers are about a third of those at 3.0; at 5.0 fewer still, but the cut cases in the first three rows fall to 61.2%.

**Tone measure** (`kunchai eval --tones`, `eval::measure_tones`). Every one-piece case is typed with tone digits, and its text is looked for among the rows a session shows (`session::rows`), beside the same cases without digits. Where each syllable ends and which tone it has are the engine's own reading of the expected text from the case's letters (`kunchai explain` shows the same), so the measure says what digits do to the ranking, not whether the lexicon's tones are right; `core::thai`'s gates and the build's sources speak for those. Left out and counted: cases of several pieces (34) and cases whose letters do not spell the expected text (8). Kept apart: the 8 cases whose letters share a final consonant between two syllables (`sawadee`, `wanee`, `saparot`, `pataya`, `ayutaya`, `mokarakom`, `yangai`, `pengai`), typed with each digit right after the syllable's own letters, before the shared consonant (`sa1wa1dee0`); see "Known limits". "One tone wrong" types a digit after every syllable with one of them wrong, once for each syllable of each case, the wrong tone turning through the four others. Measured on 2026-12-18 with the default weights:

| Typed | Tries | First row | First 3 rows | First page |
|---|---|---|---|---|
| without digits | 1,220 | 1,113 (91.2%) | 1,207 (98.9%) | 1,212 (99.3%) |
| every tone typed | 1,220 | 1,193 (97.8%) | 1,218 (99.8%) | 1,218 (99.8%) |
| the last tone only | 1,220 | 1,184 (97.0%) | 1,217 (99.8%) | 1,217 (99.8%) |
| one tone wrong | 2,481 | 1,921 (77.4%) | 2,336 (94.2%) | 2,389 (96.3%) |
| shared final, without digits | 8 | 8 | 8 | 8 |
| shared final, every tone typed | 8 | 0 | 0 | 0 |

Typing every tone puts 80 more of the 1,220 cases first (107 were not first; 27 are still not), 11 more in the first three rows and 6 more on the first page; the last tone alone gives 71 of the 80. No measured case stands lower with its tones typed than without; the 8 kept apart lose their text. `aep3` puts แอพ before the expected แอป: two spellings of one loan, both said high. A tone typed wrong costs the first row for about one case in six of those that had it (91.2% to 77.4%), and the text is still in the first three rows 94.2% of the time.

`crates/cli/tests/gates_real.rs` holds the nine percentages with digits one point under these, the count of measured cases, the count of cases a right tone moves down at 0, and the 8 cases kept apart with none of them on the first page. It also holds a table of minimal sets, each typed with a tone and its first rows required to be words said with that tone, the named word among them: `ma` 0, 3, 4 (มา, ม้า, หมา); `mai` 1, 2, 3, 4 (ใหม่, ไม่, ไม้, ไหม); `kao` and `khao` 1, 2, 4 (เก่า ข่าว, เข้า ข้าว เก้า, เขา ขาว); `suea` 1, 2, 4 (เสื่อ, เสื้อ, เสือ); `klai` 0, 2 (ไกล, ใกล้); `ka` and `na` 0, 2, 3, 4; `pa` and `paa` 1, 2 (ป่า, ป้า); `hok1`, `rak3`, `mak2`; `mai2dai2`; `pai1` ไผ่, `mak1` หมาก, `tee1` ถี่, `khrap1` คลับ and `ma4kon` หมาขน หมาคน, where a commoner word of another tone led at 6.0; `chaet3` แชท, `aep3` แอพ แอป and `lai3` ไลฟ์, loans toned by hand; and `sa1wat1dee0`, `wan0nee3`. Beside it, the user's own examples must lead their rows (`ma0` มา, `ma3` มะ then ม้า, `maa3` ม้า, `ma4` หมา, `mai2dai2` ไม่ได้, `ka2` ค่ะ, `ka3` คะ), and two sets known not to be met (`mee1` หมี่ behind มี, `laew4` เหลว behind แล้ว) must stay as listed, so that a change of the weight shows what it buys.

`tone_cost` was set on these and on a scan of the evaluation set's one-syllable buffers: each word in their first five rows typed with its own tone, 1,521 tries. With every tone typed, the gold first row is the same from 4.0 to 8.0, on the tuning half and on the held-out half, so the gold set cannot place the weight. The minimal sets need more than 4.84 (`na4`: หนา has to pass นะ). What rises with the cost is how often the first row is said with the typed tone in the scan, and what falls is how much a wrong tone is forgiven:

| `tone_cost` | 5.0 | 6.0 | 7.0 | 8.0 |
|---|---|---|---|---|
| scan: first row said with the typed tone | 88.0% | 93.8% | 96.8% | 98.4% |
| one tone wrong, still first (tuning half) | 85.4% | 81.1% | 77.1% | 71.7% |
| one tone wrong, still first (held-out half) | 86.3% | 82.3% | 77.8% | 73.2% |
| one tone wrong, in the first 3 rows (all) | 97.1% | 95.8% | 94.2% | 92.1% |

7.0 was chosen: a word that contradicts the typed tone is to stand behind the words that agree, and at 6.0 it led in one try of sixteen in the scan (ไป at `pai1`, มาก at `mak1`, ที่ at `tee1`, มาก่อน at `ma4kon`), at 7.0 in one of thirty. The price is the wrong tone: the text is still first about 4 points less often than at 6.0, and with each of the four wrong tones tried after each syllable, 53 of 9,872 tries no longer offer it at all (22 at 6.0) and 339 push it off the first page (197 at 6.0).

## Out of scope for this version

Slip repair, a web front end, Windows and macOS, turning a doubled word into `ๆ`, Thai digits, and learning new words that are not in the lexicon.

## Known limits

- **A typed tone does not always win.** A word about 1,100 times likelier than another (7 nats) stays ahead of it even when the tone typed is the other's: `mee1` gives มี before หมี่, and `laew4` gives แล้ว before เหลว. In the scan of one-syllable buffers this is 3.2% of tries. The word with the typed tone is on the next rows, and picking it there puts it first. A higher `tone_cost` would fix these and forgive a wrong tone less (see "Tone measure").
- **A wrong tone can take the word out of the list.** The rows are capped, and a word that contradicts the typed tone costs 7 nats more, so with one tone wrong the text is no longer offered in about 0.5% of tries (`pai0pa0` ไปป่ะ, `kor0` เกาะ) and is off the first page in about 3.4%. Backspace over the digit brings it back.
- **A shared final and a tone digit.** A digit ends its syllable, so a spelling that writes a final consonant once for two syllables loses the word when a digit is typed between them: `sa1wa1dee0` gives สวะดี, not สวัสดี, and `wa0nee3` gives วานี้. Written out, the final works (`sa1wat1dee0`, `wan0nee3`), and so does a digit only at the end (`sawadee0`). The 8 such cases in the evaluation set are counted apart in the tone measure.
- **Tones read by rule can be wrong.** About a third of the readings have their tones from the word's spelling read by rule, which is right for every syllable of about 96% of words where it can be checked; loan words are most of the misses. The 24 commonest loans found wrong are corrected by hand in `extra.tsv`; others remain. A word whose stored tone is wrong is pushed down by its right digit. It is still in the list.
- **The row numbers in the popup do not say which state the session is in.** fcitx5 draws `1.` to `6.` beside the rows all the time, though a digit picks a row only after the highlight has moved. The C interface does not tell the addon the state.
- **A pick at a toned buffer is remembered for the letters alone.** Picking a row at `kao4` moves it at `kao` as a pick at `kao` would: ขาว picked twice at `kao4` is the first row at `kao` too. Picking a row that contradicts the tone typed teaches nothing, so a word whose stored tone is wrong cannot be taught as the answer to its right digit.
- **Completions and tones.** Below each node of the sound index the 4 likeliest words are kept without regard to tone, so a word that agrees with the typed tones but is not among them is not offered as a completion; typed in full it is found.
- **Very fast key bursts.** With keys under about 10 ms apart, sent by a tool in a test compositor, foot and GTK4 sometimes drop one whole commit. fcitx5 sends every commit; the loss is after it, and the same happens with other input methods. Text is never reordered. Not seen at human typing speed.
- **Qt6 on native Wayland** keeps drawing a dropped preedit after the window loses and regains focus. Nothing is committed, and typing clears it. fcitx5's Korean engine shows the same in the same field.
- **Qt with the fcitx5 plugin** resets the input method when a shortcut moves the cursor (Ctrl+E in a line edit), so the buffer is dropped, where the key table says a chord leaves it. Nothing is committed.
- **Two fcitx5 processes** saving memory within about a millisecond of each other can lose one process's newest picks. No file lock is taken.
- **Correcting one word at a time at the start of a sentence.** With no word before, a phrase the engine gets wrong is learned when the whole phrase is picked as one row, or its longest right part first. Picking it one short word at a time does not always teach it (13 of 93 such cases in the evaluation set never came first), because a word picked from the start is only lifted among the readings of its own letters. After another word, it is learned within two rounds.
- **A pick teaches other buffers too.** Memory holds words, so a word taught in one buffer can change the first row of another buffer that has the same letters in it. Measured by picking each of the 4,964 first-page rows of the evaluation set's pieces twice (499 of them completions), each on an empty memory: the first row of some other piece changed about 2,500 times in all, 305 of them inside a word of that piece's own first reading (`crates/cli/tests/learn_real.rs` holds these as ratchets). Picking the right row there puts it back.
- **A word and the `h` or `r` after it.** In a small share of two-word buffers the first word, picked alone, takes a following `h` or `r` (`deehok`), because the best reading of the whole buffer reads it that way.
