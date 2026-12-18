//! The rules that turn the snapshots into lexicon entries (docs/spec.md, "Rules for the
//! build"). Reading Thai and writing the lexicon are passed in (`Readers`, `Sink`), so every
//! rule can be tested with small stand-ins.
//!
//! In order:
//! 1. The candidate words are the rows of `words.tsv` and `extra.tsv`.
//! 2. Dictionary readings, penalty 0: every Wiktionary row of either edition for the word that
//!    is not a bound or compound-only form, read from its IPA (or from its respelling when the
//!    IPA is missing or unreadable). A word with no readable Wiktionary row takes its
//!    Volubilis respellings instead, those that can be the word's (`Letters::fits_word`). A
//!    reading written in `extra.tsv` is added to either. A dictionary reading that only says
//!    the word's letters by name (พบ as พอ-บอ) gets `Settings::letter_name_penalty`.
//!    A candidate no dictionary reads is dropped when `words.tsv` marks it an abbreviation that
//!    lost its dots (`กค`), or when its every Wiktionary row is a bound form (`อุป`), unless
//!    `extra.tsv` lists it.
//! 3. A word without a dictionary reading is read by composition or by rule, whichever is
//!    cheaper (`Settings::join_cost`, `Settings::rules_cost`):
//!    - composition: the fewest dictionary words, each at least two characters long and not
//!      read only by its letters' names, that spell it exactly, their readings joined; never
//!      for a word whose first rule reading has one syllable (one written syllable). When every piece has at least
//!      `Settings::long_piece_chars` characters, composition wins however many pieces there are,
//!      and the rule readings that only add open short-a syllables to a composed one are kept
//!      after it (the linking cha of เสด็จพระราชดำเนิน, which ราช alone lacks);
//!    - rules: `g2p`'s first reading, plus those alternatives that only add or only drop open
//!      short-a syllables, each with its cost difference to the first as penalty.
//!
//!    A word with no reading from any of these is dropped.
//! 4. Formal and casual counts are looked up for lexicon words only, plus the counts written
//!    in `extra.tsv`.
//! 5. Pair counts below each register's threshold are dropped; the rest are mapped to word ids,
//!    an empty token being a sentence boundary, and pairs with a word outside the lexicon are
//!    dropped. When `extra.tsv` adds to a word's count in a register, the pairs that start
//!    with that word in that register (its sentence end included) grow by the same factor, so
//!    what follows the word keeps its share.
//! 6. Totals per register are the sums of that register's word counts (listed or not), plus
//!    `extra.tsv`'s; the number of sentences is the snapshot's.
//!
//! Tones ride beside all of this and decide none of it: which readings a word has, their
//! order and their penalties are worked out from syllables alone, as before the lexicon held
//! tones. Each reading then gets the tone of each syllable from the best source that has it
//! (`ToneSource`, best first): the IPA the syllables were read from; else the row's
//! respelling, read by the rules of the script; else the word's own spelling, read by those
//! rules (`g2p_toned`). A reading composed from dictionary words takes their tones. When two
//! rows say the same syllables with other tones (เขา rising, and high as it is said in
//! speech), the reading is given to the sink once for each. Last, tones written by hand in
//! `extra.tsv` (a loan said high where its letters say falling) replace those of every reading
//! of their word with as many syllables.
//!
//! Everything is visited in sorted order, so the same sources give the same calls to the sink.

use kunchai_core::lexicon::WordId;
use kunchai_core::phon::{Coda, Reading, Syl, Tone, TonedReading, Vowel};
use std::collections::{BTreeMap, BTreeSet};

/// IPA as syllables, each with the tone the IPA writes after it, if it writes one.
pub type IpaTones = Option<Vec<(Syl, Option<Tone>)>>;
/// A respelling as syllables, each with the tone its spelling gives by rule.
pub type RespellingTones = Option<Vec<(Syl, Tone)>>;
/// Readings by rule, each with the tone of every syllable.
pub type RuleTones = Vec<(Reading, Vec<Tone>)>;

/// The three ways to read Thai, each also with the tone of every syllable.
#[derive(Clone, Copy)]
pub struct Readers {
    /// Wiktionary IPA to syllables, tones ignored.
    pub parse_ipa: fn(&str) -> Option<Vec<Syl>>,
    /// A hyphenated Thai respelling (Wiktionary, Volubilis) to syllables.
    pub read_respelling: fn(&str) -> Option<Vec<Syl>>,
    /// Ordinary spelling to at most `k` readings by rule, best first, penalties relative to it.
    pub g2p: fn(&str, usize) -> Vec<Reading>,
    /// `parse_ipa` with the tone the IPA writes after each syllable, if it writes one.
    pub ipa_tones: fn(&str) -> IpaTones,
    /// `read_respelling` with the tone each syllable's spelling gives by rule.
    pub respelling_tones: fn(&str) -> RespellingTones,
    /// `g2p` with the tone each syllable's spelling gives by rule.
    pub g2p_tones: fn(&str, usize) -> RuleTones,
}

/// Where the lexicon goes.
pub trait Sink {
    /// Adds a word with its counts and readings. `None` if the word was refused.
    fn add_word(
        &mut self,
        thai: &str,
        formal: u32,
        casual: u32,
        readings: &[TonedReading],
    ) -> Option<WordId>;
    /// Adds counts for `next` right after `prev`; `None` is a sentence boundary.
    fn add_bigram(&mut self, prev: Option<WordId>, next: Option<WordId>, formal: u32, casual: u32);
    /// The number of word tokens each register's counts were taken from.
    fn set_totals(&mut self, formal: u64, casual: u64);
    /// The number of sentences each register's pairs were taken from.
    fn set_sentences(&mut self, formal: u64, casual: u64);
}

/// One row of `wiktionary.tsv`.
#[derive(Clone, Debug, Default)]
pub struct WiktionaryRow {
    pub word: String,
    pub respelling: String,
    pub ipa: String,
    pub tags: Vec<String>,
}

/// One row of `extra.tsv`. An empty `ipa` means "read it by rule". `tones`, when not empty,
/// are the tones the word is said with, written by hand for a word whose spelling says other
/// tones (a loan from English, said high where its letters say low or falling).
#[derive(Clone, Debug, Default)]
pub struct ExtraRow {
    pub word: String,
    pub ipa: String,
    pub tones: Vec<Tone>,
    pub formal: u64,
    pub casual: u64,
}

/// One register's counts. In a pair, `None` is a sentence boundary.
#[derive(Clone, Debug, Default)]
pub struct Counts {
    pub words: Vec<(String, u64)>,
    pub pairs: Vec<(Option<String>, Option<String>, u64)>,
    /// Tokens of words not listed in `words`: part of the register's total.
    pub rest: u64,
    /// The number of sentences the pairs were counted from; 0 when unknown.
    pub sentences: u64,
    /// The fingerprint of the candidates the counts were kept for (`crate::candidates`).
    pub candidates: Option<u64>,
}

/// Everything the build reads, in the order of the snapshot files.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    pub words: Vec<String>,
    /// Words that `words.tsv` marks `abbreviation`: the list also has them with dots.
    pub abbreviations: BTreeSet<String>,
    pub wiktionary: Vec<WiktionaryRow>,
    /// Word and respelling.
    pub volubilis: Vec<(String, String)>,
    pub extra: Vec<ExtraRow>,
    pub formal: Counts,
    pub casual: Counts,
}

/// The build's tunable numbers.
#[derive(Clone, Copy, Debug)]
pub struct Settings {
    /// Formal pairs with a lower count are dropped.
    pub min_formal_pair: u64,
    /// Casual pairs with a lower count are dropped.
    pub min_casual_pair: u64,
    /// How many readings to ask `g2p` for before filtering its alternatives.
    pub g2p_k: usize,
    /// The cost of a composed reading, per join between two dictionary words.
    pub join_cost: f32,
    /// The cost of a reading by rule.
    pub rules_cost: f32,
    /// At most this many composed readings per word, when the pieces have several readings.
    pub max_composed: usize,
    /// The penalty of a dictionary reading that only spells out the word's letters by name
    /// (พบ as พอ-บอ, from the abbreviation พ.บ.).
    pub letter_name_penalty: f32,
    /// A split whose every piece has at least this many characters is taken over rules
    /// whatever the number of pieces.
    pub long_piece_chars: usize,
    /// At most this many ways to tone one composed reading, when the pieces are said with
    /// more than one tone.
    pub max_composed_tones: usize,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            min_formal_pair: 5,
            min_casual_pair: 2,
            g2p_k: 8,
            join_cost: 1.0,
            rules_cost: 2.5,
            max_composed: 4,
            letter_name_penalty: 12.0,
            long_piece_chars: 3,
            max_composed_tones: 4,
        }
    }
}

/// Where a word's readings came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Wiktionary,
    Volubilis,
    Extra,
    Composed,
    Rules,
}

impl Source {
    pub fn name(self) -> &'static str {
        match self {
            Source::Wiktionary => "wiktionary",
            Source::Volubilis => "volubilis",
            Source::Extra => "extra",
            Source::Composed => "composed",
            Source::Rules => "rules",
        }
    }
}

/// Where the tones of a reading came from, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ToneSource {
    /// Tones written by hand in `extra.tsv` for a word whose spelling says other tones. They
    /// replace the tones of every reading of the word with as many syllables.
    ExtraTones,
    /// The tone letters of the Wiktionary IPA the syllables were read from.
    WiktionaryIpa,
    /// The tone letters of an IPA written by hand in `extra.tsv`.
    ExtraIpa,
    /// A Wiktionary respelling, read by the rules of the script.
    WiktionaryRespelling,
    /// A Volubilis respelling, read by the same rules. Weaker: Volubilis respells less
    /// carefully than Wiktionary does.
    VolubilisRespelling,
    /// The tones of the dictionary words the reading is composed from.
    Parts,
    /// The word's own spelling, read by rule (`g2p_toned`).
    Rules,
    /// No source gave a tone for every syllable: stored as mid.
    Unknown,
}

impl ToneSource {
    pub fn name(self) -> &'static str {
        match self {
            ToneSource::ExtraTones => "extra.tsv tones, written by hand",
            ToneSource::WiktionaryIpa => "Wiktionary IPA",
            ToneSource::ExtraIpa => "extra.tsv IPA",
            ToneSource::WiktionaryRespelling => "a Wiktionary respelling, by rule",
            ToneSource::VolubilisRespelling => "a Volubilis respelling, by rule",
            ToneSource::Parts => "the words it is composed from",
            ToneSource::Rules => "its spelling, by rule",
            ToneSource::Unknown => "no source (stored as mid)",
        }
    }
}

/// One way to tone the syllables of a reading, and where it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Toned {
    pub tones: Vec<Tone>,
    pub from: ToneSource,
}

/// A word's readings while the lexicon is built, each with the ways its syllables are toned
/// (at least one). The readings, their order and their penalties never depend on the tones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub readings: Vec<Reading>,
    /// For each reading, at the same place: its tonings, in the order they were met.
    pub tones: Vec<Vec<Toned>>,
}

impl Entry {
    /// Adds `syls` unless a reading with the same syllables is there; then the lower penalty
    /// is kept. Either way the reading gains each of `tonings` it does not have yet.
    pub fn push(&mut self, syls: Vec<Syl>, penalty: f32, tonings: Vec<Toned>) {
        let at = match self.readings.iter().position(|r| r.syls == syls) {
            Some(at) => {
                self.readings[at].penalty = self.readings[at].penalty.min(penalty);
                at
            }
            None => {
                self.readings.push(Reading { syls, penalty });
                self.tones.push(Vec::new());
                self.readings.len() - 1
            }
        };
        for toned in tonings {
            if !self.tones[at]
                .iter()
                .any(|known| known.tones == toned.tones)
            {
                self.tones[at].push(toned);
            }
        }
    }

    /// The readings as the lexicon stores them: each once for each of its tonings.
    pub fn toned(&self) -> Vec<TonedReading> {
        (self.readings.iter().zip(&self.tones))
            .flat_map(|(reading, tonings)| {
                tonings.iter().map(|toned| TonedReading {
                    syls: reading.syls.clone(),
                    tones: toned.tones.clone(),
                    penalty: reading.penalty,
                })
            })
            .collect()
    }
}

/// Finds the tones of a reading: see the module note.
struct Toner<'r> {
    readers: &'r Readers,
    k: usize,
}

impl Toner<'_> {
    /// The tones the IPA writes, when it reads as exactly `syls` and tones every syllable.
    fn ipa(&self, ipa: &str, syls: &[Syl]) -> Option<Vec<Tone>> {
        let read = (self.readers.ipa_tones)(ipa)?;
        (read.len() == syls.len() && read.iter().zip(syls).all(|(a, b)| a.0 == *b))
            .then(|| {
                read.iter()
                    .map(|(_, tone)| *tone)
                    .collect::<Option<Vec<Tone>>>()
            })
            .flatten()
    }

    /// The tones the respelling gives by rule, when it reads as exactly `syls`.
    fn respelling(&self, respelling: &str, syls: &[Syl]) -> Option<Vec<Tone>> {
        if respelling.is_empty() {
            return None;
        }
        let read = (self.readers.respelling_tones)(respelling)?;
        (read.len() == syls.len() && read.iter().zip(syls).all(|(a, b)| a.0 == *b))
            .then(|| read.iter().map(|(_, tone)| *tone).collect())
    }

    /// The tones the word's spelling gives by rule to its rule reading that is exactly `syls`.
    fn rules(&self, word: &str, syls: &[Syl]) -> Option<Vec<Tone>> {
        (self.readers.g2p_tones)(word, self.k)
            .into_iter()
            .find(|(reading, tones)| reading.syls == syls && tones.len() == syls.len())
            .map(|(_, tones)| tones)
    }

    /// The first of `sources` that gives tones, else the word's spelling by rule, else mid.
    fn tone(
        &self,
        word: &str,
        syls: &[Syl],
        sources: &[(ToneSource, Option<Vec<Tone>>)],
    ) -> Vec<Toned> {
        let found = (sources.iter())
            .find_map(|(from, tones)| Some((*from, tones.clone()?)))
            .or_else(|| Some((ToneSource::Rules, self.rules(word, syls)?)))
            .unwrap_or((ToneSource::Unknown, vec![Tone::Mid; syls.len()]));
        vec![Toned {
            tones: found.1,
            from: found.0,
        }]
    }
}

/// What the build did, for the report.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    /// Candidate words.
    pub words_in: usize,
    /// Words in the lexicon, by where their readings came from.
    pub by_source: BTreeMap<Source, usize>,
    /// Readings in the lexicon, by where their tones came from.
    pub tones_by_source: BTreeMap<ToneSource, usize>,
    /// Of those, the readings that say the syllables of an earlier reading of their word
    /// with other tones.
    pub tone_variants: usize,
    /// Words dropped for having no reading, with their formal and casual counts, most
    /// frequent first.
    pub dropped: Vec<(String, u64, u64)>,
    /// Dictionary rows (Wiktionary or Volubilis) for candidate words that no reader could read.
    pub unreadable_rows: usize,
    /// Abbreviations with their dots lost (`words.tsv` tag `abbreviation`) that no dictionary
    /// reads, so they are not words.
    pub dropped_abbreviations: Vec<String>,
    /// Words whose every Wiktionary row is a bound or compound-only form and that no other
    /// dictionary reads: they occur only inside longer words.
    pub dropped_bound: Vec<String>,
    /// Volubilis respellings refused because they cannot be the word's (see `fits_word`):
    /// word and respelling.
    pub misfit_respellings: Vec<(String, String)>,
    /// Words with a dictionary reading that spells out their letters by name.
    pub letter_name_words: Vec<String>,
    /// Registers whose count snapshots were made for another set of candidates: a word added
    /// since has no corpus counts until the snapshot is made again.
    pub stale_counts: Vec<&'static str>,
    /// Pairs kept from each register, and distinct pairs given to the sink.
    pub formal_pairs: usize,
    pub casual_pairs: usize,
    pub pairs: usize,
    /// Word tokens per register, and how many of them are lexicon words.
    pub formal_total: u64,
    pub casual_total: u64,
    pub formal_covered: u64,
    pub casual_covered: u64,
}

/// True for a Wiktionary row that is a bound or compound-only form: tagged so, or written with
/// the trailing hyphen or dot such forms carry.
fn is_bound(row: &WiktionaryRow) -> bool {
    row.tags.iter().any(|t| t == "bound")
        || row.respelling.trim_end().ends_with('-')
        || row
            .ipa
            .trim_matches(|c: char| c == '/' || c == '[' || c == ']' || c.is_whitespace())
            .ends_with('.')
}

fn non_empty(syls: Option<Vec<Syl>>) -> Option<Vec<Syl>> {
    syls.filter(|s| !s.is_empty())
}

/// Adds `syls` to `readings` unless a reading with the same syllables is there; then the lower
/// penalty is kept.
fn push_reading(readings: &mut Vec<Reading>, syls: Vec<Syl>, penalty: f32) {
    match readings.iter_mut().find(|r| r.syls == syls) {
        Some(same) => same.penalty = same.penalty.min(penalty),
        None => readings.push(Reading { syls, penalty }),
    }
}

/// The rule readings of `word` as an entry, toned by rule.
fn rule_entry(word: &str, rules: &[Reading], toner: &Toner) -> Entry {
    let mut entry = Entry::default();
    for rule in rules {
        let tonings = toner.tone(word, &rule.syls, &[]);
        entry.push(rule.syls.clone(), rule.penalty, tonings);
    }
    entry
}

/// An open short-a syllable: short อะ with no final consonant (any onset or cluster).
fn is_open_short_a(syl: Syl) -> bool {
    syl.vowel() == Vowel::A && !syl.is_long() && syl.coda() == Coda::None
}

/// An open syllable with a short vowel: what rules make of a final consonant that is in fact
/// silent (the ธ of ถัทธ, the ธิ of บุริมสิทธิ).
fn is_open_short(syl: Syl) -> bool {
    !syl.is_long() && syl.coda() == Coda::None
}

/// True when `long` is `short` with open short-a syllables inserted (at least zero).
fn adds_short_a(short: &[Syl], long: &[Syl]) -> bool {
    // can[i][j]: short[..i] becomes long[..j].
    let mut can = vec![vec![false; long.len() + 1]; short.len() + 1];
    can[0][0] = true;
    for i in 0..=short.len() {
        for j in 0..=long.len() {
            if i == 0 && j == 0 {
                continue;
            }
            let matched = i > 0 && j > 0 && short[i - 1] == long[j - 1] && can[i - 1][j - 1];
            let inserted = j > 0 && is_open_short_a(long[j - 1]) && can[i][j - 1];
            can[i][j] = matched || inserted;
        }
    }
    can[short.len()][long.len()]
}

/// True when `alt` differs from `first` only by added, or only by dropped, open short-a
/// syllables.
pub fn differs_by_short_a(first: &[Syl], alt: &[Syl]) -> bool {
    first != alt
        && ((alt.len() > first.len() && adds_short_a(first, alt))
            || (alt.len() < first.len() && adds_short_a(alt, first)))
}

/// The rule readings kept for a word: the first, then the short-a alternatives, penalties
/// relative to the first.
pub fn rule_readings(word: &str, readers: &Readers, k: usize) -> Vec<Reading> {
    let all = (readers.g2p)(word, k);
    let Some(first) = all.iter().find(|r| !r.syls.is_empty()) else {
        return Vec::new();
    };
    let mut kept = vec![Reading {
        syls: first.syls.clone(),
        penalty: 0.0,
    }];
    for alt in &all {
        if differs_by_short_a(&first.syls, &alt.syls) {
            push_reading(
                &mut kept,
                alt.syls.clone(),
                (alt.penalty - first.penalty).max(0.0),
            );
        }
    }
    kept
}

/// The fewest dictionary words (each of two or more characters) that spell `word` exactly,
/// as byte ranges; `None` if there is no such split into two or more words. Among splits with
/// as few pieces, the one found first scanning from the left (longest last piece) is taken.
pub fn split<T>(word: &str, dictionary: &BTreeMap<String, T>) -> Option<Vec<(usize, usize)>> {
    let bounds: Vec<usize> = word
        .char_indices()
        .map(|(i, _)| i)
        .chain([word.len()])
        .collect();
    let n = bounds.len() - 1;
    // best[j]: fewest pieces for the first j characters, and where the last piece starts.
    let mut best: Vec<Option<(usize, usize)>> = vec![None; n + 1];
    best[0] = Some((0, 0));
    for j in 2..=n {
        for i in 0..=j - 2 {
            let Some((pieces, _)) = best[i] else { continue };
            if i == 0 && j == n {
                continue;
            }
            if !dictionary.contains_key(&word[bounds[i]..bounds[j]]) {
                continue;
            }
            if best[j].is_none_or(|(fewest, _)| pieces + 1 < fewest) {
                best[j] = Some((pieces + 1, i));
            }
        }
    }
    best[n]?;
    let mut ranges = Vec::new();
    let mut j = n;
    while j > 0 {
        let (_, i) = best[j]?;
        ranges.push((bounds[i], bounds[j]));
        j = i;
    }
    ranges.reverse();
    Some(ranges)
}

/// The readings of `word` composed from the readings of its pieces: every combination, the
/// pieces' first readings first, at most `max` of them, penalty the sum of the pieces'. Each
/// is toned as its pieces are: every combination of their tonings, the first of each piece
/// first, at most `max_tones` for one reading.
pub fn composed_readings(
    word: &str,
    pieces: &[(usize, usize)],
    dictionary: &BTreeMap<String, Entry>,
    max: usize,
    max_tones: usize,
) -> Entry {
    let options: Vec<&Entry> = pieces
        .iter()
        .map(|&(a, b)| &dictionary[&word[a..b]])
        .collect();
    let mut choice = vec![0usize; options.len()];
    let mut out = Entry::default();
    while out.readings.len() < max {
        let mut syls = Vec::new();
        let mut penalty = 0.0;
        let mut tonings: Vec<Vec<Tone>> = vec![Vec::new()];
        for (piece, &c) in options.iter().zip(&choice) {
            syls.extend_from_slice(&piece.readings[c].syls);
            penalty += piece.readings[c].penalty;
            // The last piece's tonings turn fastest, as its readings do.
            tonings = (tonings.iter())
                .flat_map(|so_far| {
                    piece.tones[c].iter().map(move |toned| {
                        let mut joined = so_far.clone();
                        joined.extend_from_slice(&toned.tones);
                        joined
                    })
                })
                .take(max_tones.max(1))
                .collect();
        }
        let tonings = (tonings.into_iter())
            .map(|tones| Toned {
                tones,
                from: ToneSource::Parts,
            })
            .collect();
        out.push(syls, penalty, tonings);
        // Next combination, the last piece turning fastest.
        let mut at = options.len();
        loop {
            if at == 0 {
                return out;
            }
            at -= 1;
            choice[at] += 1;
            if choice[at] < options[at].readings.len() {
                break;
            }
            choice[at] = 0;
        }
    }
    out
}

/// What the build knows of each Thai consonant letter, from `g2p` of the letter alone.
pub struct Letters {
    /// The letter's name as one syllable: ก กอ.
    names: BTreeMap<char, Syl>,
    /// The onsets the letter can give a syllable.
    onsets: BTreeMap<char, Vec<kunchai_core::phon::Onset>>,
}

impl Letters {
    pub fn new(readers: &Readers) -> Letters {
        let mut names = BTreeMap::new();
        let mut onsets: BTreeMap<char, Vec<kunchai_core::phon::Onset>> = BTreeMap::new();
        let first = |text: &str| {
            (readers.g2p)(text, 1)
                .first()
                .and_then(|r| r.syls.first().copied())
        };
        for letter in '\u{0E01}'..='\u{0E2E}' {
            let Some(syl) = first(&letter.to_string()) else {
                continue;
            };
            if letter != 'ฤ' && letter != 'ฦ' {
                names.insert(letter, syl);
            }
            onsets.entry(letter).or_default().push(syl.onset());
        }
        // ฑ is d in some words (บัณฑิต), th in others (มณฑล).
        if let Some(d) = first("ด") {
            onsets.entry('ฑ').or_default().push(d.onset());
        }
        Letters { names, onsets }
    }

    /// True when `syls` is the word's letters said by name, one syllable a letter: พบ as
    /// พอ-บอ. Only for a word of consonant letters alone.
    pub fn spells_names(&self, word: &str, syls: &[Syl]) -> bool {
        let letters: Vec<char> = word.chars().collect();
        letters.len() >= 2
            && letters.len() == syls.len()
            && letters
                .iter()
                .zip(syls)
                .all(|(letter, syl)| self.names.get(letter) == Some(syl))
    }

    /// True when the onsets of `syls`, in order, can each be given by a different consonant
    /// letter of `word`, in order (ท before ร may give s, as in ทราย).
    fn onsets_fit(&self, word: &str, syls: &[Syl]) -> bool {
        let letters: Vec<char> = word.chars().collect();
        let s_sound = self.onsets.get(&'ส').and_then(|o| o.first().copied());
        let mut at = 0;
        'syllables: for syl in syls {
            while at < letters.len() {
                let letter = letters[at];
                at += 1;
                let gives = self
                    .onsets
                    .get(&letter)
                    .is_some_and(|o| o.contains(&syl.onset()));
                let thr =
                    letter == 'ท' && letters.get(at) == Some(&'ร') && Some(syl.onset()) == s_sound;
                if gives || thr {
                    continue 'syllables;
                }
            }
            return false;
        }
        true
    }

    /// Whether a respelling (read as `syls`) can be the word's, judged against the word's
    /// letters and its rule readings `rules`, vowel length ignored. It fits when a rule
    /// reading is the same. Otherwise it cannot be the word's when its onsets do not fit
    /// the word's consonant letters in order; when it is a rule reading cut short at the
    /// start, or at the end (see `cut_at_end`); or when it has two or more syllables fewer
    /// than every rule reading. Longer respellings are not refused for their length: linking
    /// syllables (ปะ-ระ-สิด-ตะ-วิด-ทะ-ยา) are what the dictionary is for. With no rule reading
    /// there is nothing to judge by, and it fits.
    pub fn fits_word(&self, word: &str, syls: &[Syl], rules: &[Reading]) -> bool {
        if rules.is_empty() {
            return true;
        }
        let short = |s: &[Syl]| s.iter().map(|syl| syl.with_long(false)).collect::<Vec<_>>();
        let mine = short(syls);
        if rules.iter().any(|r| short(&r.syls) == mine) {
            return true;
        }
        if !self.onsets_fit(word, syls) {
            return false;
        }
        let n = mine.len();
        // The same without open short-a syllables, which a respelling may add or drop.
        let no_a = |s: &[Syl]| {
            s.iter()
                .copied()
                .filter(|syl| !is_open_short_a(*syl))
                .collect::<Vec<_>>()
        };
        for reading in rules {
            let rule = short(&reading.syls);
            // อับ-ปะ-ยด for อัปยศอดสู: cut short once its added ปะ is set aside. Only for a
            // respelling shorter than the rule reading, whose syllables are not all short a.
            let cut_without_a =
                n < rule.len() && whole_syllables_cut(&no_a(&reading.syls), &no_a(syls));
            if cut_at_end(&reading.syls, syls) || cut_without_a {
                return false;
            }
            if n < rule.len() && rule[rule.len() - n..] == mine[..] {
                return false;
            }
        }
        rules.iter().any(|r| r.syls.len() < n + 2)
    }
}

/// True when `mine` is the start of `rule`, vowel length ignored, and what `rule` has after
/// it is not all open short syllables.
fn whole_syllables_cut(rule: &[Syl], mine: &[Syl]) -> bool {
    let n = mine.len();
    n > 0
        && n < rule.len()
        && rule[..n]
            .iter()
            .zip(mine)
            .all(|(x, y)| x.with_long(false) == y.with_long(false))
        && !rule[n..].iter().all(|syl| is_open_short(*syl))
}

/// True when `mine` is `rule` cut short at the end: whole syllables missing (unless all that
/// is missing is open short syllables, as a final silent consonant gives: ถัทธ ถัด, บุริมสิทธิ
/// บุ-ริม-มะ-สิด), or the last syllable missing its final consonant (เพชรตาแมว เพ็ด-ตา-แม,
/// ปลาตะเพียน ปฺลา-ตะ-เพีย). Vowel length is ignored.
fn cut_at_end(rule: &[Syl], mine: &[Syl]) -> bool {
    let n = mine.len();
    if n == 0 || n > rule.len() {
        return false;
    }
    let same = |a: &[Syl], b: &[Syl]| {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(x, y)| x.with_long(false) == y.with_long(false))
    };
    if n < rule.len() {
        return whole_syllables_cut(rule, mine);
    }
    let (last, cut) = (rule[n - 1], mine[n - 1]);
    same(&rule[..n - 1], &mine[..n - 1])
        && last.coda() != Coda::None
        && cut.with_long(false)
            == Syl::new(last.onset(), last.glide(), last.vowel(), false, Coda::None)
}

fn saturate(count: u64) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Runs the build: reads every candidate, then hands words, pairs and totals to `sink`.
pub fn run(
    sources: &Sources,
    readers: &Readers,
    settings: &Settings,
    sink: &mut dyn Sink,
) -> Result<Report, String> {
    let mut report = Report::default();

    let mut extra: BTreeMap<&str, (u64, u64, Vec<&str>)> = BTreeMap::new();
    let mut said: BTreeMap<&str, &[Tone]> = BTreeMap::new();
    for row in &sources.extra {
        if !crate::tsv::is_thai_word(&row.word) {
            return Err(format!(
                "extra.tsv: `{}` is not a pure Thai-script word",
                row.word
            ));
        }
        let entry = extra.entry(&row.word).or_default();
        entry.0 += row.formal;
        entry.1 += row.casual;
        if !row.ipa.is_empty() {
            entry.2.push(&row.ipa);
        }
        if !row.tones.is_empty() && said.insert(&row.word, &row.tones).is_some() {
            return Err(format!("extra.tsv: `{}` is given tones twice", row.word));
        }
    }

    let candidates = crate::candidates::candidates(
        sources.words.iter().map(String::as_str),
        extra.keys().copied(),
    );
    report.words_in = candidates.len();
    let fingerprint = crate::candidates::fingerprint(candidates.iter().copied());
    for (name, counts) in [("formal", &sources.formal), ("casual", &sources.casual)] {
        if counts.candidates != Some(fingerprint) {
            report.stale_counts.push(name);
        }
    }

    let mut wiktionary: BTreeMap<&str, Vec<&WiktionaryRow>> = BTreeMap::new();
    let mut bound_only: BTreeSet<&str> = BTreeSet::new();
    for row in &sources.wiktionary {
        if !candidates.contains(row.word.as_str()) {
            continue;
        }
        if is_bound(row) {
            bound_only.insert(&row.word);
        } else {
            wiktionary.entry(&row.word).or_default().push(row);
        }
    }
    bound_only.retain(|word| !wiktionary.contains_key(word));
    let letters = Letters::new(readers);
    let mut volubilis: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (word, respelling) in &sources.volubilis {
        if candidates.contains(word.as_str()) {
            volubilis.entry(word).or_default().push(respelling);
        }
    }

    // Dictionary readings.
    let toner = Toner {
        readers,
        k: settings.g2p_k,
    };
    let mut dictionary: BTreeMap<String, Entry> = BTreeMap::new();
    let mut source: BTreeMap<&str, Source> = BTreeMap::new();
    for &word in &candidates {
        let mut readings = Entry::default();
        let mut from = None;
        for row in wiktionary.get(word).into_iter().flatten() {
            let from_ipa = (!row.ipa.is_empty())
                .then(|| non_empty((readers.parse_ipa)(&row.ipa)))
                .flatten();
            let read_ipa = from_ipa.is_some();
            let syls = from_ipa.or_else(|| {
                (!row.respelling.is_empty())
                    .then(|| non_empty((readers.read_respelling)(&row.respelling)))
                    .flatten()
            });
            match syls {
                Some(syls) => {
                    let penalty = if letters.spells_names(word, &syls) {
                        settings.letter_name_penalty
                    } else {
                        0.0
                    };
                    let ipa = read_ipa.then(|| toner.ipa(&row.ipa, &syls)).flatten();
                    let respelt = toner.respelling(&row.respelling, &syls);
                    let tonings = toner.tone(
                        word,
                        &syls,
                        &[
                            (ToneSource::WiktionaryIpa, ipa),
                            (ToneSource::WiktionaryRespelling, respelt),
                        ],
                    );
                    readings.push(syls, penalty, tonings);
                    from = Some(Source::Wiktionary);
                }
                None => report.unreadable_rows += 1,
            }
        }
        if readings.readings.is_empty() && volubilis.contains_key(word) {
            let rules = (readers.g2p)(word, settings.g2p_k);
            for respelling in volubilis.get(word).into_iter().flatten() {
                match non_empty((readers.read_respelling)(respelling)) {
                    Some(syls) if !letters.fits_word(word, &syls, &rules) => {
                        report
                            .misfit_respellings
                            .push((word.to_string(), respelling.to_string()));
                    }
                    Some(syls) => {
                        let penalty = if letters.spells_names(word, &syls) {
                            settings.letter_name_penalty
                        } else {
                            0.0
                        };
                        let respelt = toner.respelling(respelling, &syls);
                        let tonings =
                            toner.tone(word, &syls, &[(ToneSource::VolubilisRespelling, respelt)]);
                        readings.push(syls, penalty, tonings);
                        from = Some(Source::Volubilis);
                    }
                    None => report.unreadable_rows += 1,
                }
            }
        }
        for ipa in extra.get(word).map(|e| e.2.as_slice()).unwrap_or_default() {
            let syls = non_empty((readers.parse_ipa)(ipa))
                .ok_or_else(|| format!("extra.tsv: cannot read the IPA `{ipa}` of `{word}`"))?;
            let written = toner.ipa(ipa, &syls);
            let tonings = toner.tone(word, &syls, &[(ToneSource::ExtraIpa, written)]);
            readings.push(syls, 0.0, tonings);
            from = from.or(Some(Source::Extra));
        }
        if let Some(from) = from {
            if readings.readings.iter().any(|r| r.penalty > 0.0) {
                report.letter_name_words.push(word.to_string());
            }
            dictionary.insert(word.to_string(), readings);
            source.insert(word, from);
        }
    }

    // Composition or rules for the rest. A word read only by its letters' names (สต as
    // สอ-ตอ) is no piece: สตรีม is not สอ-ตอ-รีม.
    let pieces: BTreeMap<String, Entry> = dictionary
        .iter()
        .filter(|(_, entry)| {
            (entry.readings.iter()).any(|r| r.penalty < settings.letter_name_penalty)
        })
        .map(|(word, entry)| (word.clone(), entry.clone()))
        .collect();
    let mut lexicon: BTreeMap<&str, Entry> = BTreeMap::new();
    for &word in &candidates {
        if let Some(readings) = dictionary.get(word) {
            lexicon.insert(word, readings.clone());
            continue;
        }
        // No dictionary reads it. An abbreviation that lost its dots, or a form that only
        // occurs bound inside longer words, is not a word to type: a rule reading would be
        // made up. A word written in extra.tsv by hand is a word whatever the dictionaries say.
        let by_hand = extra.contains_key(word);
        if sources.abbreviations.contains(word) && !by_hand {
            report.dropped_abbreviations.push(word.to_string());
            continue;
        }
        if bound_only.contains(word) && !by_hand {
            report.dropped_bound.push(word.to_string());
            continue;
        }
        let rules = rule_readings(word, readers, settings.g2p_k);
        let one_syllable = rules.first().is_some_and(|r| r.syls.len() == 1);
        let composed = if one_syllable {
            None
        } else {
            split(word, &pieces).map(|split| {
                let long = |&(a, b): &(usize, usize)| {
                    word[a..b].chars().count() >= settings.long_piece_chars
                };
                // Pieces this long are words, not syllables that happen to be words: their
                // dictionary readings beat rules however many there are.
                let cost = if split.iter().all(long) {
                    0.0
                } else {
                    settings.join_cost * (split.len() - 1) as f32
                };
                let readings = composed_readings(
                    word,
                    &split,
                    &pieces,
                    settings.max_composed,
                    settings.max_composed_tones,
                );
                (cost, readings, split.iter().all(long))
            })
        };
        let chosen = match composed {
            Some((cost, mut readings, all_long))
                if rules.is_empty() || cost <= settings.rules_cost =>
            {
                // The pieces' free forms lack the linking syllables a compound may have (ราช
                // in เสด็จพระราชดำเนิน is raːt alone, raːt.t͡ɕʰa inside): a rule reading that
                // only adds open short-a syllables to a composed one is kept too.
                if all_long {
                    for rule in &rules {
                        let links = |c: &Reading| {
                            rule.syls.len() > c.syls.len() && adds_short_a(&c.syls, &rule.syls)
                        };
                        if readings.readings.iter().any(links) {
                            let tonings = toner.tone(word, &rule.syls, &[]);
                            readings.push(rule.syls.clone(), rule.penalty, tonings);
                        }
                    }
                }
                Some((Source::Composed, readings))
            }
            _ if !rules.is_empty() => Some((Source::Rules, rule_entry(word, &rules, &toner))),
            _ => None,
        };
        match chosen {
            Some((from, readings)) => {
                lexicon.insert(word, readings);
                source.insert(word, from);
            }
            None => report.dropped.push((word.to_string(), 0, 0)),
        }
    }

    // Tones written by hand replace those of every reading with as many syllables. They come
    // last and change no reading, so no other word is read differently for them.
    for (&word, &tones) in &said {
        let entry = lexicon.get_mut(word).ok_or_else(|| {
            format!("extra.tsv: `{word}` is given tones but is not in the lexicon")
        })?;
        let mut fitted = false;
        for (reading, tonings) in entry.readings.iter().zip(entry.tones.iter_mut()) {
            if reading.syls.len() == tones.len() {
                *tonings = vec![Toned {
                    tones: tones.to_vec(),
                    from: ToneSource::ExtraTones,
                }];
                fitted = true;
            }
        }
        if !fitted {
            return Err(format!(
                "extra.tsv: `{word}` is given {} tones, and no reading of it has as many syllables",
                tones.len()
            ));
        }
    }

    let formal_words: BTreeMap<&str, u64> = sources
        .formal
        .words
        .iter()
        .map(|(w, c)| (w.as_str(), *c))
        .collect();
    let casual_words: BTreeMap<&str, u64> = sources
        .casual
        .words
        .iter()
        .map(|(w, c)| (w.as_str(), *c))
        .collect();
    let extra_formal: u64 = extra.values().map(|e| e.0).sum();
    let extra_casual: u64 = extra.values().map(|e| e.1).sum();
    report.formal_total = formal_words.values().sum::<u64>() + sources.formal.rest + extra_formal;
    report.casual_total = casual_words.values().sum::<u64>() + sources.casual.rest + extra_casual;
    sink.set_totals(report.formal_total, report.casual_total);
    sink.set_sentences(sources.formal.sentences, sources.casual.sentences);

    for entry in &mut report.dropped {
        entry.1 = formal_words.get(entry.0.as_str()).copied().unwrap_or(0);
        entry.2 = casual_words.get(entry.0.as_str()).copied().unwrap_or(0);
    }
    report
        .dropped
        .sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)).then_with(|| a.0.cmp(&b.0)));

    let mut ids: BTreeMap<&str, WordId> = BTreeMap::new();
    for (&word, entry) in &lexicon {
        let (extra_formal, extra_casual) = extra.get(word).map_or((0, 0), |e| (e.0, e.1));
        let formal = formal_words.get(word).copied().unwrap_or(0);
        let casual = casual_words.get(word).copied().unwrap_or(0);
        let id = sink.add_word(
            word,
            saturate(formal + extra_formal),
            saturate(casual + extra_casual),
            &entry.toned(),
        );
        if let Some(id) = id {
            ids.insert(word, id);
            *report.by_source.entry(source[word]).or_default() += 1;
            for tonings in &entry.tones {
                report.tone_variants += tonings.len().saturating_sub(1);
                for toned in tonings {
                    *report.tones_by_source.entry(toned.from).or_default() += 1;
                }
            }
            report.formal_covered += formal + extra_formal;
            report.casual_covered += casual + extra_casual;
        }
    }

    let token = |t: &Option<String>| -> Option<Option<WordId>> {
        match t {
            None => Some(None),
            Some(word) => ids.get(word.as_str()).map(|id| Some(*id)),
        }
    };
    // A pair after a word that extra.tsv boosts grows by the word's boost: the corpus count
    // and the added count, over the corpus count.
    let boost = |word: &Option<String>, corpus: &BTreeMap<&str, u64>, formal: bool| {
        let word = word.as_deref()?;
        let (f, c) = extra.get(word).map(|e| (e.0, e.1))?;
        let added = if formal { f } else { c };
        let seen = corpus.get(word).copied().unwrap_or(0);
        (added > 0 && seen > 0).then_some((seen + added, seen))
    };
    type Pair = (Option<WordId>, Option<WordId>);
    let mut pairs: BTreeMap<Pair, (u64, u64)> = BTreeMap::new();
    for (counts, words, min, kept, formal) in [
        (
            &sources.formal,
            &formal_words,
            settings.min_formal_pair,
            &mut report.formal_pairs,
            true,
        ),
        (
            &sources.casual,
            &casual_words,
            settings.min_casual_pair,
            &mut report.casual_pairs,
            false,
        ),
    ] {
        for (prev_word, next, count) in &counts.pairs {
            if *count < min || (prev_word.is_none() && next.is_none()) {
                continue;
            }
            let (Some(prev), Some(next)) = (token(prev_word), token(next)) else {
                continue;
            };
            let count = &match boost(prev_word, words, formal) {
                Some((num, den)) => {
                    let grown = (u128::from(*count) * u128::from(num) + u128::from(den / 2))
                        / u128::from(den);
                    u64::try_from(grown).unwrap_or(u64::MAX)
                }
                None => *count,
            };
            let entry = pairs.entry((prev, next)).or_default();
            if formal {
                entry.0 += count;
            } else {
                entry.1 += count;
            }
            *kept += 1;
        }
    }
    report.pairs = pairs.len();
    for ((prev, next), (formal, casual)) in pairs {
        sink.add_bigram(prev, next, saturate(formal), saturate(casual));
    }
    Ok(report)
}

impl Report {
    /// The report as printed after a build: counts, the most frequent dropped words, pairs and
    /// coverage.
    pub fn render(&self, output_bytes: usize) -> String {
        let mut out = String::new();
        let words: usize = self.by_source.values().sum();
        out.push_str(&format!(
            "words in: {}\nwords in the lexicon: {words}\n",
            self.words_in
        ));
        for (source, count) in &self.by_source {
            out.push_str(&format!("  from {}: {count}\n", source.name()));
        }
        let readings: usize = self.tones_by_source.values().sum();
        out.push_str(&format!(
            "readings in the lexicon: {readings}, of which {} say the syllables of another reading of their word with other tones\n",
            self.tone_variants
        ));
        for (source, count) in &self.tones_by_source {
            out.push_str(&format!("  tones from {}: {count}\n", source.name()));
        }
        out.push_str(&format!(
            "dictionary rows no reader could read: {}\n",
            self.unreadable_rows
        ));
        out.push_str(&format!(
            "words dropped for having no reading: {}\n",
            self.dropped.len()
        ));
        if !self.dropped.is_empty() {
            out.push_str("  most frequent (formal, casual):\n");
            for (word, formal, casual) in self.dropped.iter().take(30) {
                out.push_str(&format!("    {word}\t{formal}\t{casual}\n"));
            }
        }
        let list = |out: &mut String, title: &str, words: &[String]| {
            out.push_str(&format!("{title}: {}\n", words.len()));
            for chunk in words.chunks(12) {
                out.push_str(&format!("    {}\n", chunk.join(" ")));
            }
        };
        list(
            &mut out,
            "abbreviations without dots that no dictionary reads, dropped",
            &self.dropped_abbreviations,
        );
        list(
            &mut out,
            "bound forms that no dictionary reads alone, dropped",
            &self.dropped_bound,
        );
        list(
            &mut out,
            "words with a letter-name reading, penalised",
            &self.letter_name_words,
        );
        out.push_str(&format!(
            "Volubilis respellings that cannot be the word's, refused: {}\n",
            self.misfit_respellings.len()
        ));
        if !self.stale_counts.is_empty() {
            out.push_str(&format!(
                "WARNING: the {} count snapshots were made for other words than words.tsv and extra.tsv hold; make them again (data/SOURCES.md)\n",
                self.stale_counts.join(" and ")
            ));
        }
        out.push_str(&format!(
            "pairs kept: formal {}, casual {}, distinct {}\n",
            self.formal_pairs, self.casual_pairs, self.pairs
        ));
        let share = |covered: u64, total: u64| {
            if total == 0 {
                0.0
            } else {
                100.0 * covered as f64 / total as f64
            }
        };
        out.push_str(&format!(
            "token mass covered by lexicon words: formal {:.2}% of {}, casual {:.2}% of {}\n",
            share(self.formal_covered, self.formal_total),
            self.formal_total,
            share(self.casual_covered, self.casual_total),
            self.casual_total
        ));
        out.push_str(&format!("output: {output_bytes} bytes\n"));
        out
    }
}

#[cfg(test)]
mod tests;
