# Sources

One row per file in `data/sources/`. Raw upstream files are not committed: put them in
`data/raw/` (git-ignored) under the names below, then run the command from the repository root.
The command gives the same bytes from the same upstream files.

| File | Origin | Upstream generated | Downloaded | SHA-256 of upstream file | Licence | Rows | Command |
|---|---|---|---|---|---|---|---|
| `wiktionary.tsv` | English edition: <https://kaikki.org/dictionary/Thai/kaikki.org-dictionary-Thai.jsonl>, saved as `data/raw/kaikki-en-thai.jsonl`. Thai edition: <https://kaikki.org/thwiktionary/ไทย/kaikki.org-dictionary-ไทย.jsonl>, saved as `data/raw/kaikki-th-thai.jsonl` | English: extracted 2026-10-30 from the enwiktionary dump of 2026-10-01. Thai: extracted 2026-12-14 from the thwiktionary dump of 2026-12-02 | 2026-12-17 | `kaikki-en-thai.jsonl`: `a9afaf7191a4e2d9d976a893a58fb68039bce657784ca8af7cab48d35e0a2e66`; `kaikki-th-thai.jsonl`: `6d7165c3165c7395d4fee1ecff54f9c94f1adadd45805dec2c697343d6865448` | CC BY-SA 4.0 | 47,803 (18,589 en, 29,214 th) | `cargo run --release -p kunchai-lexgen -- snapshot wiktionary --en data/raw/kaikki-en-thai.jsonl --th data/raw/kaikki-th-thai.jsonl --out data/sources/wiktionary.tsv` |
| `words.tsv` | PyThaiNLP 3e686883: <https://raw.githubusercontent.com/PyThaiNLP/pythainlp/3e68688306dd5a86511be486c27d50349cf74f59/pythainlp/corpus/words_th.txt> saved as `data/raw/pythainlp-words_th.txt`; <https://raw.githubusercontent.com/PyThaiNLP/pythainlp/3e68688306dd5a86511be486c27d50349cf74f59/pythainlp/corpus/countries_th.txt> saved as `data/raw/pythainlp-countries_th.txt`. thai-province-data 5c6c1085: <https://raw.githubusercontent.com/kongvut/thai-province-data/5c6c1085ab91656d502fe2b3295152f2f6cbee0c/data/raw/provinces.json> saved as `data/raw/thai-province-data-provinces.json` | PyThaiNLP commit of 2026-12-16 (`words_th.txt` is byte-identical at tag v5.4.1); thai-province-data commit of 2026-12-09 | 2026-12-17 | `pythainlp-words_th.txt`: `35f65d43ea83b5b981134d5edc3b9afcb64b4ba96146900fc4d312f2940c3265`; `pythainlp-countries_th.txt`: `d51a3eb88574086126a4629fba5b4306c7cf5a3738dfceb7fa4e72ee5edfa5c9`; `thai-province-data-provinces.json`: `1c54489057f950107b61bef7bc2849679b3de61ef78a81f33e0f0bcd884c5f07` | PyThaiNLP lists: CC0-1.0 (PyThaiNLP's label); thai-province-data: MIT | 61,058 (60,670 word, 243 country, 77 province, 68 abbreviation) | `cargo run --release -p kunchai-lexgen -- snapshot words --words data/raw/pythainlp-words_th.txt --countries data/raw/pythainlp-countries_th.txt --provinces data/raw/thai-province-data-provinces.json --out data/sources/words.tsv` |
| `tnc-unigram.tsv`, `tnc-bigram.tsv` | Thai National Corpus (Chulalongkorn University) lists mirrored by PyThaiNLP: <https://raw.githubusercontent.com/PyThaiNLP/pythainlp/3e68688306dd5a86511be486c27d50349cf74f59/pythainlp/corpus/tnc_freq.txt> saved as `data/raw/pythainlp-tnc_freq.txt`; <https://github.com/PyThaiNLP/pythainlp-corpus/releases/download/tnc-v2017/201705_2gram.txt> saved as `data/raw/tnc-201705_2gram.txt` | Word counts: PyThaiNLP commit of 2026-12-16 (byte-identical at tag v5.4.1). Pair counts: TNC list of May 2017, PyThaiNLP release `tnc-v2017` | 2026-12-17 | `pythainlp-tnc_freq.txt`: `554984d62e8735e2705bb30b06096d5710d0c9011e340ab717134e10d6dd0dda`; `tnc-201705_2gram.txt`: `e749a603d4d2df2a012180d093313cdfdc30cdf3af3eb537f592beffd52e509a` | CC0-1.0 (PyThaiNLP's label; no upstream licence from the Thai National Corpus was found) | unigram 25,649; bigram 526,320 | `cargo run --release -p kunchai-lexgen -- snapshot tnc --unigram data/raw/pythainlp-tnc_freq.txt --bigram data/raw/tnc-201705_2gram.txt --words data/sources/words.tsv --extra data/sources/extra.tsv --min-count 5 --out-unigram data/sources/tnc-unigram.tsv --out-bigram data/sources/tnc-bigram.tsv` |
| `vistec-unigram.tsv`, `vistec-bigram.tsv` | VISTEC-TP-TH-2021, train split, OSKut repository commit 0c103cde: <https://raw.githubusercontent.com/mrpeerat/OSKut/0c103cde154fe7b93ac8228b9bb1123a992b51c8/VISTEC-TP-TH-2021/train/VISTEC-TP-TH-2021_train_proprocessed.txt> saved as `data/raw/vistec-tp-th-2021-train.txt` | Dataset published 2021 (tweets of 2017–2019), file at commit 0c103cde | 2026-12-17 | `vistec-tp-th-2021-train.txt`: `397f85546eb0df84a9bc28328eea7c2ab6739a8e5e8466159406276cc7820481` | CC BY-SA 3.0 | unigram 18,296; bigram 151,379 | `cargo run --release -p kunchai-lexgen -- snapshot vistec --train data/raw/vistec-tp-th-2021-train.txt --words data/sources/words.tsv --extra data/sources/extra.tsv --min-count 2 --out-unigram data/sources/vistec-unigram.tsv --out-bigram data/sources/vistec-bigram.tsv` |
| `volubilis.tsv` | Volubilis Database: <https://sourceforge.net/projects/belisan/files/VOLUBILIS%20Database.xlsx/download> saved as `data/raw/volubilis-database.xlsx` | v. 26.3 (Nov. 2026) | 2026-12-17 | `volubilis-database.xlsx`: `69108b92fed8c17b45d3b168a236f54bb3541d98663917fb4ecb75e77613287d` | CC BY-SA 4.0 | 40,046 | `cargo run --release -p kunchai-lexgen -- snapshot volubilis --xlsx data/raw/volubilis-database.xlsx --out data/sources/volubilis.tsv` |
| `extra.tsv` | Written by hand for this project | 2026-12-18 | not downloaded | none: no upstream file | CC BY-SA 4.0 | 76 | edited by hand; keep the rows sorted in byte order (`LC_ALL=C sort`) under the header |

## Notes

### Counts are kept for candidate words only

The four count files (`tnc-*.tsv`, `vistec-*.tsv`) keep only the counts the build can use: words
of `words.tsv` and `extra.tsv` (the candidates), and pairs whose two sides are candidates or
sentence boundaries. Everything else is kept only as sums, in two special rows:

- In `tnc-unigram.tsv` and `vistec-unigram.tsv`, the row with an empty word holds the tokens of
  every pure Thai-script word that is not a candidate, so the rows still sum to the corpus's
  Thai-script word tokens (the register's total).
- In `tnc-bigram.tsv` and `vistec-bigram.tsv`, the row with both fields empty holds the number of
  sentences: the larger of the sentence-start and sentence-end pair sums over every pure
  Thai-script word, before any pair is dropped.
- In `tnc-unigram.tsv` and `vistec-unigram.tsv`, the row `#candidates` holds, in its count
  field, a fingerprint (64-bit FNV-1a) of the candidates the file was made for.

So the count files depend on `words.tsv` and `extra.tsv`: **after changing either, run the
`tnc` and `vistec` commands again**, or a new candidate has no counts. The build compares the
`#candidates` rows with the candidates it reads: when they differ it prints a WARNING line, and
`crates/lexgen/tests/build.rs` fails. The snapshot commands and the build take the candidates
from one function (`crates/lexgen/src/candidates.rs`). Dropping the
non-candidate rows did not change the build: at the same thresholds, `lexicon.bin` was
byte-identical with and without them (SHA-256 `f6624311…7b88`, 3,707,151 bytes, both ways).

### `wiktionary.tsv`

The build takes each word's syllables from the `ipa` column, or from `respelling` when a row
has no IPA, and since lexicon format 2 also the tone of each syllable: the IPA's tone letters,
or the respelling read by the rules of the script. The snapshot itself did not change for that.

Columns: `word edition n respelling ipa tags`, sorted by word, edition, n (byte order). `n`
counts a word's distinct pronunciations in one edition, in the order the dump gives them.
`tags` is comma-separated: `bound` marks a bound or compound-only form (English raw tag
`bound form` or `when in combination`; Thai tag `compound`), `approximate` a hand-written
respelling from a Thai-edition entry that has no `th-pron` template; other upstream labels are
kept lowercased, with the Thai edition's Thai-language labels put into English.

The per-language files used here are marked **deprecated** by kaikki.org ("will be removed in
the near future") in favour of the raw wiktextract dumps
(<https://kaikki.org/dictionary/rawdata.html> for English Wiktionary,
<https://kaikki.org/thwiktionary/rawdata.html> for Thai Wiktionary). Those hold every language
in one file (24.8 GB and 1.6 GB uncompressed, at the dates above). Reading them would need: a filter on
`lang_code == "th"` (the per-language files are already filtered), reading `.gz` or a
decompressed copy, and checking the field layout again, since the per-language files are
post-processed (some categories removed, some data disambiguated) and the raw dumps are not.
The `sounds` array this command reads is produced by wiktextract itself, so it is expected to
be the same.

### `words.tsv`

Columns: `word tag`. `tag` is `word` (PyThaiNLP `words_th.txt`), `country` (PyThaiNLP
`countries_th.txt`) or `province` (thai-province-data, `name.th`); a string on two lists has a
row for each. A fourth tag, `abbreviation`, is added beside the `word` row of a string that
`words_th.txt` also lists with dots (`กค` and `ก.ค.`): 68 strings. Such a string is usually
the abbreviation with its dots lost; the build keeps it only when a dictionary reads it (25 are
dropped, among them กค, มก, สว, รร; 43 such as พอ, รอ, ชม, ทีวี are ordinary words and stay). Only pure Thai-script strings are kept: 1,440 entries with spaces, digits, dots,
Latin letters, ๆ or ฯ were dropped.

### `tnc-unigram.tsv`, `tnc-bigram.tsv`

Columns: `word count` and `prev next count`. An empty `prev` or `next` is a sentence boundary
(the upstream token `<s/>`). Only pure Thai-script words are counted (55,500 upstream types,
2.3% of the token mass, are punctuation, Latin, abbreviations with dots, ๆ or ฯ), and of those
only candidates are listed: the other 24,974 Thai-script types (636,238 tokens) are summed into
the empty-word row. Pairs keep only candidates and boundaries, never boundary next to boundary;
4,633,721 sentences.

**Pair threshold: 5.** Of 1,326,915 upstream pairs, the 526,319 with a count of at least 5
whose words are candidates are kept (the research note's threshold). The build keeps every
formal pair in the snapshot by default (`--min-formal-pair 5`). `lexicon.bin` is 4.9 MB with
it, well under the spec's 12 MB; raise the flag if the file ever grows past 12 MB. The
threshold was 12 before, to keep `data/sources/` under an arbitrary 25 MB; that cost pairs
such as หนัก ไหม (seen 6 times), which the user's example `ngannakmai` needs.

### `vistec-unigram.tsv`, `vistec-bigram.tsv`

Columns as for the TNC files. Derived counts only; the tweets are not committed. Each line of
the upstream file is one tweet, tokens separated by `|`. Counting rules: the annotations
`<msp value="…">…</msp>`, `<ne>…</ne>` and `<compound>…</compound>` are removed and the text as
written is counted (the chat spelling, not the standard one); a trailing ๆ is removed and a
lone ๆ is skipped; any token that is not then a pure Thai-script word (a space, Latin, digits,
emoji, punctuation) is a sentence boundary, as are the start and end of the tweet; a run of
boundaries counts once. 2,445,258 word tokens, 420,108 sentences. Of 59,001 distinct words,
18,294 are candidates and listed; the other 40,707 (128,744 tokens, most of them words seen
once: names, elongations, key mashing) are summed into the empty-word row.

**Pair threshold: 2.** Of 579,823 distinct pairs, the 151,378 seen at least twice whose words
are candidates are kept.
`kunchai-lexgen build` uses the same threshold by default (`--min-casual-pair 2`).

### `volubilis.tsv`

The build takes the syllables of a word no Wiktionary edition has from its respelling, and
since lexicon format 2 also their tones, read from the same respelling by the rules of the
script. The snapshot itself did not change for that.

Columns: `word respelling`, sorted. The respelling is the `SYLLAB` column, in the Thai
respelling notation Wiktionary uses, syllables joined by `-` (spaces between the words of a
phrase are turned into `-`). Kept: entries whose Thai is one pure Thai-script word, with a
complete `SYLLAB`. Passed over: 66,126 entries with no `SYLLAB` or one cut short with `...`
or `…`, 1,757 whose Thai is not one Thai word (spaces, digits, brackets, trailing hyphens),
and 220 that list alternative spellings that cannot be paired with their respellings. No-break
spaces and stray whitespace are trimmed and brackets removed; ` = ` and `;` separate
alternatives.

### `extra.tsv`

Columns: `word ipa tones formal casual note`. Words and readings the sources lack: chat particles and
chat spellings, common chat and profane words missing from `words_th.txt` (แม่ง, สัส, เชี่ย,
ฟิน, เปย์, ทวิต and others, each chosen by hand, never by a count threshold), and ปลายประสาท.
ณ (TNC 9,288) was tried and taken out again: it put ณ before นะ for `na`.
The note on each row says why it is there and where its reading comes from. `ipa` is in
Wiktionary's notation, read by the same reader; empty means the word is read like any other
(dictionary, then composition, then rules), which for most new words means Wiktionary's
reading. A row is never added to make one evaluation case pass: the whole phrase
โรคปลายประสาท, added for the user's example `lokpaiprasat`, was taken out, and so were rows for
คุณแม่, มาหา, วันนี้ and ไข่ไก่ that changed nothing (they are in `words.tsv` already).
`tones`, when not empty, is one digit for each syllable, as they are typed (0 mid, 1 low,
2 falling, 3 high, 4 rising): how the word is said, for a word no dictionary reads whose
spelling says other tones. They replace the tones of every reading with that many syllables and
change no reading. The 24 rows that have them are loans from English (ไลฟ์, แชท, แอพ, โพส,
...), found among the 260 commonest words without a Wiktionary IPA, whose letters say mid, low
or falling where they are said high; the tones are written as they are said, and the note on
each row says what the letters say. These words were in `words.tsv` already, so the candidates
and the count snapshots are unchanged.
`formal` and `casual` are counts added to the corpus counts, and to the totals, to give chat
particles a sensible standing. The build scales the pairs that start with such a word (its
sentence end included) by the same factor, so what follows the word keeps its share. A new
word's corpus counts come from the count snapshots, so run the `tnc` and `vistec` commands
again after adding one.

### Size

`data/sources/` holds 29.6 MB (`tnc-bigram.tsv` 16.6 MB of it); `crates/lexgen/tests/snapshots.rs`
keeps it under 40 MB and every file under 20 MB, and says why. The count files keep only
candidates (see above), TNC pairs below 5 and VISTEC pairs seen once are dropped, and both
unigram lists count only Thai-script words.
