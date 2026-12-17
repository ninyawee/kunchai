# Attribution

Everything under `data/`, and the `lexicon.bin` built from it, is licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/) (full text in `data/LICENSE`).
It is built from the works below, whose authors must be credited wherever the data or
`lexicon.bin` is shared. `data/SOURCES.md` gives each file's origin, date and hash.

## Wiktionary

`data/sources/wiktionary.tsv` holds pronunciations of Thai words taken from:

- **English Wiktionary**, by its contributors, <https://en.wiktionary.org/>, licensed under
  [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Taken from the enwiktionary
  dump dated 2026-10-01, as extracted on 2026-10-30.
- **Thai Wiktionary** (วิกิพจนานุกรม), by its contributors, <https://th.wiktionary.org/>,
  licensed under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Taken from the
  thwiktionary dump dated 2026-12-02, as extracted on 2026-12-14.

Both were obtained as machine-readable data from [kaikki.org](https://kaikki.org/), made with
[wiktextract](https://github.com/tatuylonen/wiktextract) by Tatu Ylonen (Tatu Ylonen,
*Wiktextract: Wiktionary as Machine-Readable Structured Data*, Proceedings of LREC 2022,
pp. 1317–1325):

- <https://kaikki.org/dictionary/Thai/index.html> (English edition, Thai words)
- <https://kaikki.org/thwiktionary/ไทย/index.html> (Thai edition, Thai words)

**Changes made.** The data was transformed: of each entry only the headword and its
pronunciation fields were kept (the hyphenated Thai respelling, the IPA string and a few
labels such as "bound form" or "colloquial"); definitions, translations, examples and all other
fields were dropped; headwords not written purely in Thai script were dropped; repeated
pronunciations were merged and labels were renamed into one short English vocabulary.

## Other sources

<!-- Each further source gets its own section here, in the form above: what was taken, the
authors to credit, the licence, where it was obtained, its date, and what was changed. -->

None yet.
