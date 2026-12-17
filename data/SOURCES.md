# Sources

One row per file in `data/sources/`. Raw upstream files are not committed: put them in
`data/raw/` (git-ignored) under the names below, then run the command from the repository root.
The command gives the same bytes from the same upstream files.

| File | Origin | Upstream generated | Downloaded | SHA-256 of upstream file | Licence | Rows | Command |
|---|---|---|---|---|---|---|---|
| `wiktionary.tsv` | English edition: <https://kaikki.org/dictionary/Thai/kaikki.org-dictionary-Thai.jsonl>, saved as `data/raw/kaikki-en-thai.jsonl`. Thai edition: <https://kaikki.org/thwiktionary/ไทย/kaikki.org-dictionary-ไทย.jsonl>, saved as `data/raw/kaikki-th-thai.jsonl` | English: extracted 2026-10-30 from the enwiktionary dump of 2026-10-01. Thai: extracted 2026-12-14 from the thwiktionary dump of 2026-12-02 | 2026-12-17 | `kaikki-en-thai.jsonl`: `a9afaf7191a4e2d9d976a893a58fb68039bce657784ca8af7cab48d35e0a2e66`; `kaikki-th-thai.jsonl`: `6d7165c3165c7395d4fee1ecff54f9c94f1adadd45805dec2c697343d6865448` | CC BY-SA 4.0 | 47,803 (18,589 en, 29,214 th) | `cargo run --release -p kunchai-lexgen -- snapshot wiktionary --en data/raw/kaikki-en-thai.jsonl --th data/raw/kaikki-th-thai.jsonl --out data/sources/wiktionary.tsv` |

## Notes

### `wiktionary.tsv`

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
