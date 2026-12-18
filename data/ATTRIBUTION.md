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
pronunciations were merged and labels were renamed into one short English vocabulary. The built
`lexicon.bin` holds, from these fields, each word's syllables and the tone of each.

## Volubilis

`data/sources/volubilis.tsv` holds Thai respellings taken from the **VOLUBILIS Database**
(Multilingual Thai Database Tha-Eng-Fra), v. 26.3 (Nov. 2026), by Belisan,
<https://belisan-volubilis.blogspot.com/>, licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). Obtained from
<https://sourceforge.net/projects/belisan/files/VOLUBILIS%20Database.xlsx/download>.

**Changes made.** Only the Thai headword and its `SYLLAB` respelling were kept; entries that
are not one Thai-script word, or whose respelling is missing or cut short, were dropped;
whitespace and brackets were removed and alternatives split. The built `lexicon.bin` holds, from
the respelling, the syllables and their tones of words Wiktionary does not have.

## VISTEC-TP-TH-2021

`data/sources/vistec-unigram.tsv` and `data/sources/vistec-bigram.tsv` hold word and word-pair
counts computed from the train split of **VISTEC-TP-TH-2021**, by the Vidyasirimedhi Institute
of Science and Technology and Chiang Mai University (Peerat Limkonchotiwat, Wannaphong
Phatthiyaphaibun, Raheem Sarwar, Ekapol Chuangsuwanich, Sarana Nutanong; corpus by Saroj
Buaphanngam, Pornwipa Chaisomkhun, Chayanin Boonsongsak), licensed under
[CC BY-SA 3.0](https://creativecommons.org/licenses/by-sa/3.0/). Obtained from
<https://github.com/mrpeerat/OSKut/tree/0c103cde154fe7b93ac8228b9bb1123a992b51c8/VISTEC-TP-TH-2021>.
Cite: Limkonchotiwat et al., *Handling Cross- and Out-of-Domain Samples in Thai Word
Segmentation*, Findings of ACL-IJCNLP 2021, pp. 1003–1016.

**Changes made.** Only counts are kept: how often each Thai-script word occurs, and how often
each pair of words (or a word and a sentence boundary) occurs side by side, pairs seen once
dropped. The tweets themselves are not included. CC BY-SA 3.0 lets an adaptation be shared
under a later version of the licence, so these counts are part of the CC BY-SA 4.0 data.

## Thai National Corpus

`data/sources/tnc-unigram.tsv` and `data/sources/tnc-bigram.tsv` hold word and word-pair counts
from the **Thai National Corpus**, Department of Linguistics, Faculty of Arts, Chulalongkorn
University (<https://www.arts.chula.ac.th/ling/tnc/>). They were obtained from the copies
mirrored by the [PyThaiNLP](https://github.com/PyThaiNLP/pythainlp) project (`tnc_freq.txt`,
and `201705_2gram.txt` from <https://github.com/PyThaiNLP/pythainlp-corpus>). PyThaiNLP labels
these files CC0-1.0; that label is PyThaiNLP's, and no licence statement from the Thai
National Corpus itself was found.

**Changes made.** Words not written purely in Thai script were dropped; pairs seen fewer than
5 times were dropped. Only the words the lexicon could hold are listed one by one, with their
pairs; the counts of every other word are kept as one sum.

## PyThaiNLP word lists

`data/sources/words.tsv` holds the word list `words_th.txt` and the country names
`countries_th.txt` of **PyThaiNLP** (Wannaphong Phatthiyaphaibun and contributors,
<https://github.com/PyThaiNLP/pythainlp>), labelled by PyThaiNLP
[CC0-1.0](https://creativecommons.org/publicdomain/zero/1.0/).

**Changes made.** Entries not written purely in Thai script (spaces, digits, dots, Latin
letters, ๆ, ฯ) were dropped, and each row is tagged with the list it came from.

## thai-province-data

The province names in `data/sources/words.tsv` come from **thai-province-data** by Kongvut
Sangkla, <https://github.com/kongvut/thai-province-data>, licensed under the MIT License
(Copyright (c) 2025 Kongvut Sangkla). Only the Thai names of the 77 provinces were taken. Its licence:

> MIT License
>
> Copyright (c) 2025 Kongvut Sangkla
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

## Written for this project

`data/sources/extra.tsv` was written by hand for kunchai and is licensed under
[CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).
