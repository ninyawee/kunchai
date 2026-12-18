//! The lexicon: Thai words, how each is said, and how often each is used alone and after
//! another word. See docs/spec.md, "Lexicon".
//!
//! A lexicon is built once by `LexiconBuilder` (in `kunchai-lexgen`, or in a test) into bytes,
//! and read back by `Lexicon::from_bytes`. The byte format belongs to this module alone.
//!
//! # File format, version 2
//!
//! Integers are little-endian. A *varint* is an unsigned LEB128 number: seven bits a byte, low
//! bits first, the top bit set on every byte but the last.
//!
//! ```text
//! magic      8 bytes   "KUNCHAI\0"
//! version    u32       2
//! words      varint    number of words, W
//! totals     4 varint  formal tokens, casual tokens, formal sentences, casual sentences
//! W words, in ascending byte order of their text:
//!     text       varint length, then that many bytes of UTF-8
//!     counts     2 varint: formal, casual
//!     readings   varint number of readings (at least 1), then for each:
//!                    varint number of syllables (at least 1)
//!                    that many u16: `Syl::bits`
//!                    that many bytes: `Tone::id`, the tone of each syllable in order
//!                    f32: the penalty, finite and not negative
//! rows       varint    number of words that have at least one pair after them
//! each row, in ascending order of the first word:
//!     first      varint: its id minus the previous row's id minus 1 (the id itself in row 1)
//!     entries    varint number of pairs in the row (at least 1), then for each, in ascending
//!                order of the second word:
//!                    varint: its id minus the previous entry's id minus 1
//!                    2 varint: formal count, casual count
//! checksum   u64       over every byte before it
//! ```
//!
//! A word's id is its position in the word list. The id W stands for the sentence boundary:
//! as a first word it is the start of a sentence, as a second word the end of one.
//!
//! Version 1 had no tones: a reading was its syllables and its penalty. A version 1 file is
//! refused (`LexiconError::UnsupportedVersion`), since a tone cannot be made up when the file
//! is read; the lexicon is built again from `data/sources`.

use crate::prelude::*;
mod sounds;

use crate::phon::{Syl, Tone, TonedReading};
use alloc::collections::BTreeMap;

pub use sounds::{SoundIndex, SoundNode, Sounding};

/// A word's position in a lexicon. Only meaningful for the lexicon that produced it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct WordId(pub u32);

/// Why bytes could not be read as a lexicon.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum LexiconError {
    /// Not a kunchai lexicon at all.
    BadMagic,
    /// A kunchai lexicon in a format version this build cannot read.
    UnsupportedVersion(u32),
    /// Truncated or inconsistent; the message says where.
    Corrupt(String),
}

impl core::fmt::Display for LexiconError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            LexiconError::BadMagic => write!(f, "not a kunchai lexicon file"),
            LexiconError::UnsupportedVersion(v) => write!(
                f,
                "the lexicon file has format version {v} and this build reads only version {FORMAT_VERSION}: build the lexicon again with `kunchai-lexgen build`, or install kunchai again with `ops/install.sh`"
            ),
            LexiconError::Corrupt(what) => write!(f, "lexicon file is damaged: {what}"),
        }
    }
}

impl core::error::Error for LexiconError {}

/// How often something was seen, in each register.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counts {
    /// In edited text.
    pub formal: u32,
    /// In chat and social posts.
    pub casual: u32,
}

impl Counts {
    fn add(&mut self, formal: u32, casual: u32) {
        self.formal = self.formal.saturating_add(formal);
        self.casual = self.casual.saturating_add(casual);
    }
}

/// The size of each register's corpus: a number of word tokens, or of sentences.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Totals {
    pub formal: u64,
    pub casual: u64,
}

/// The first bytes of every lexicon file.
pub const MAGIC: &[u8; 8] = b"KUNCHAI\0";

/// The format version this build writes and reads.
pub const FORMAT_VERSION: u32 = 2;

/// The builder's own id for the sentence boundary. Word ids stay below it.
const BOUNDARY: u32 = u32::MAX;

struct BuilderWord {
    text: String,
    counts: Counts,
    readings: Vec<TonedReading>,
}

/// Collects words and counts, then writes the lexicon bytes.
///
/// Counts come from two registers: `formal` (edited text) and `casual` (chat and social
/// posts). They are stored apart so the decoder can weigh them, not blended here.
///
/// The ids `add_word` returns are for `add_bigram` on the same builder. The built file orders
/// words by their text, so a `Lexicon` read from it numbers them differently: ask it with
/// `Lexicon::find`.
#[derive(Default)]
pub struct LexiconBuilder {
    words: Vec<BuilderWord>,
    by_text: BTreeMap<String, u32>,
    pairs: BTreeMap<(u32, u32), Counts>,
    totals: Totals,
    sentences: Totals,
}

impl LexiconBuilder {
    pub fn new() -> LexiconBuilder {
        LexiconBuilder::default()
    }

    /// The number of word tokens each register's counts were taken from, so counts can be
    /// turned into probabilities. A register's total is never written lower than the sum of
    /// its word counts.
    pub fn set_totals(&mut self, formal_tokens: u64, casual_tokens: u64) {
        self.totals = Totals {
            formal: formal_tokens,
            casual: casual_tokens,
        };
    }

    /// The number of sentences each register's counts were taken from: how often the sentence
    /// boundary was seen. A register's number is never written lower than the sum of its
    /// sentence-start pair counts or of its sentence-end pair counts.
    pub fn set_sentences(&mut self, formal_sentences: u64, casual_sentences: u64) {
        self.sentences = Totals {
            formal: formal_sentences,
            casual: casual_sentences,
        };
    }

    /// Adds a word. Adding a word that is already there adds its counts and merges its
    /// readings (same syllables and tones keep the lower penalty) and returns the same id.
    /// A word with no reading cannot be typed and is refused: returns `None`.
    ///
    /// A reading with no syllables, without exactly one tone for each syllable, or with a
    /// penalty that is not a finite number, is not a reading and is dropped; a negative
    /// penalty is stored as 0. A word whose text is empty or holds a control character is
    /// refused.
    pub fn add_word(
        &mut self,
        thai: &str,
        formal: u32,
        casual: u32,
        readings: &[TonedReading],
    ) -> Option<WordId> {
        if thai.is_empty() || thai.chars().any(char::is_control) {
            return None;
        }
        let usable = || {
            readings.iter().filter(|reading| {
                !reading.syls.is_empty()
                    && reading.tones.len() == reading.syls.len()
                    && reading.penalty.is_finite()
            })
        };
        let id = match self.by_text.get(thai) {
            Some(&id) => id,
            None => {
                usable().next()?;
                let id = u32::try_from(self.words.len())
                    .ok()
                    .filter(|&id| id < BOUNDARY - 1)?;
                self.words.push(BuilderWord {
                    text: thai.to_string(),
                    counts: Counts::default(),
                    readings: Vec::new(),
                });
                self.by_text.insert(thai.to_string(), id);
                id
            }
        };
        let word = &mut self.words[id as usize];
        word.counts.add(formal, casual);
        for reading in usable() {
            let penalty = if reading.penalty > 0.0 {
                reading.penalty
            } else {
                0.0
            };
            let same = |known: &&mut TonedReading| {
                known.syls == reading.syls && known.tones == reading.tones
            };
            match word.readings.iter_mut().find(same) {
                Some(known) => known.penalty = known.penalty.min(penalty),
                None => word.readings.push(TonedReading {
                    syls: reading.syls.clone(),
                    tones: reading.tones.clone(),
                    penalty,
                }),
            }
        }
        Some(WordId(id))
    }

    /// Counts for `next` directly after `prev`. `None` stands for a sentence boundary: before
    /// the first word (`prev`) or after the last (`next`). Repeated pairs add up.
    ///
    /// A pair of two boundaries, a pair with both counts zero, and a pair naming an id this
    /// builder did not give out are ignored.
    pub fn add_bigram(
        &mut self,
        prev: Option<WordId>,
        next: Option<WordId>,
        formal: u32,
        casual: u32,
    ) {
        let known = |id: Option<WordId>| match id {
            Some(WordId(id)) => ((id as usize) < self.words.len()).then_some(id),
            None => Some(BOUNDARY),
        };
        let (Some(prev), Some(next)) = (known(prev), known(next)) else {
            return;
        };
        if (prev == BOUNDARY && next == BOUNDARY) || (formal == 0 && casual == 0) {
            return;
        }
        self.pairs
            .entry((prev, next))
            .or_default()
            .add(formal, casual);
    }

    /// Writes the lexicon. The same words, counts and pairs give the same bytes, whatever
    /// order they were added in; only the order of one word's readings follows the calls.
    pub fn build(self) -> Vec<u8> {
        let mut order: Vec<u32> = (0..self.words.len() as u32).collect();
        order.sort_unstable_by(|&a, &b| {
            self.words[a as usize]
                .text
                .as_bytes()
                .cmp(self.words[b as usize].text.as_bytes())
        });
        let boundary = self.words.len() as u32;
        let mut file_id = vec![0u32; self.words.len()];
        for (position, &id) in order.iter().enumerate() {
            file_id[id as usize] = position as u32;
        }
        let renumber = |id: u32| {
            if id == BOUNDARY {
                boundary
            } else {
                file_id[id as usize]
            }
        };

        let mut pairs: Vec<(u32, u32, Counts)> = self
            .pairs
            .iter()
            .map(|(&(prev, next), &counts)| (renumber(prev), renumber(next), counts))
            .collect();
        pairs.sort_unstable_by_key(|&(prev, next, _)| (prev, next));

        let mut totals = Totals::default();
        for word in &self.words {
            totals.formal += u64::from(word.counts.formal);
            totals.casual += u64::from(word.counts.casual);
        }
        let (mut starts, mut ends) = (Totals::default(), Totals::default());
        for &(prev, next, counts) in &pairs {
            let side = if prev == boundary {
                &mut starts
            } else if next == boundary {
                &mut ends
            } else {
                continue;
            };
            side.formal += u64::from(counts.formal);
            side.casual += u64::from(counts.casual);
        }

        let mut out = Vec::new();
        out.extend_from_slice(MAGIC);
        out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        put_varint(&mut out, u64::from(boundary));
        put_varint(&mut out, self.totals.formal.max(totals.formal));
        put_varint(&mut out, self.totals.casual.max(totals.casual));
        put_varint(
            &mut out,
            self.sentences.formal.max(starts.formal).max(ends.formal),
        );
        put_varint(
            &mut out,
            self.sentences.casual.max(starts.casual).max(ends.casual),
        );

        for &id in &order {
            let word = &self.words[id as usize];
            put_varint(&mut out, word.text.len() as u64);
            out.extend_from_slice(word.text.as_bytes());
            put_varint(&mut out, u64::from(word.counts.formal));
            put_varint(&mut out, u64::from(word.counts.casual));
            put_varint(&mut out, word.readings.len() as u64);
            for reading in &word.readings {
                put_varint(&mut out, reading.syls.len() as u64);
                for syl in &reading.syls {
                    out.extend_from_slice(&syl.bits().to_le_bytes());
                }
                out.extend(reading.tones.iter().map(|tone| tone.id()));
                out.extend_from_slice(&reading.penalty.to_le_bytes());
            }
        }

        let rows = pairs.chunk_by(|a, b| a.0 == b.0);
        put_varint(&mut out, rows.clone().count() as u64);
        let mut after_prev = 0u32;
        for row in rows {
            put_varint(&mut out, u64::from(row[0].0 - after_prev));
            after_prev = row[0].0 + 1;
            put_varint(&mut out, row.len() as u64);
            let mut after_next = 0u32;
            for &(_, next, counts) in row {
                put_varint(&mut out, u64::from(next - after_next));
                after_next = next + 1;
                put_varint(&mut out, u64::from(counts.formal));
                put_varint(&mut out, u64::from(counts.casual));
            }
        }

        let sum = checksum(&out);
        out.extend_from_slice(&sum.to_le_bytes());
        out
    }
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A 64-bit sum in which every step is a one-to-one function of the state, so two inputs of
/// one length that differ in a single byte never share a sum.
fn checksum(bytes: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325 ^ bytes.len() as u64;
    let mut step = |value: u64| {
        sum = (sum ^ value).wrapping_mul(PRIME);
        sum ^= sum >> 29;
    };
    let (words, rest) = bytes.as_chunks::<8>();
    for &word in words {
        step(u64::from_le_bytes(word));
    }
    for &byte in rest {
        step(u64::from(byte));
    }
    sum
}

fn corrupt<T>(what: impl Into<String>) -> Result<T, LexiconError> {
    Err(LexiconError::Corrupt(what.into()))
}

/// A cursor over the file's bytes that reports running off the end instead of panicking.
struct Bytes<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn take(&mut self, count: usize, what: &str) -> Result<&'a [u8], LexiconError> {
        if count > self.left() {
            return corrupt(format!("the file ends inside {what}"));
        }
        let taken = &self.bytes[self.at..self.at + count];
        self.at += count;
        Ok(taken)
    }

    fn varint(&mut self, what: &str) -> Result<u64, LexiconError> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let Some(&byte) = self.bytes.get(self.at) else {
                return corrupt(format!("the file ends inside {what}"));
            };
            self.at += 1;
            let bits = u64::from(byte & 0x7f);
            if shift == 63 && bits > 1 {
                break;
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        corrupt(format!("{what} is not a number"))
    }

    fn small(&mut self, what: &str) -> Result<u32, LexiconError> {
        match u32::try_from(self.varint(what)?) {
            Ok(value) => Ok(value),
            Err(_) => corrupt(format!("{what} is too large")),
        }
    }

    /// A count of things that each take at least `each` bytes, so a damaged count cannot ask
    /// for more memory than the file is long.
    fn count(&mut self, each: usize, what: &str) -> Result<u32, LexiconError> {
        let count = self.small(what)?;
        if count as usize > self.left() / each {
            return corrupt(format!("{what} is more than the file holds"));
        }
        Ok(count)
    }
}

/// The fewest bytes a word, a reading and a pair can take in the file.
const WORD_BYTES: usize = 12;
const READING_BYTES: usize = 8;
const PAIR_BYTES: usize = 3;

/// A read-only lexicon.
pub struct Lexicon {
    text: String,
    text_start: Vec<u32>,
    counts: Vec<Counts>,
    reading_start: Vec<u32>,
    syl_start: Vec<u32>,
    syls: Vec<Syl>,
    /// The tone of each syllable of `syls`, at the same place.
    tones: Vec<Tone>,
    penalties: Vec<f32>,
    row_start: Vec<u32>,
    pair_next: Vec<u32>,
    pair_counts: Vec<Counts>,
    /// For each word and then the boundary: what a pair count after it is divided by.
    contexts: Vec<Counts>,
    totals: Totals,
    sentences: Totals,
    sounds: SoundIndex,
}

impl Lexicon {
    /// Reads bytes written by `LexiconBuilder::build`. Never panics on bad input.
    pub fn from_bytes(bytes: &[u8]) -> Result<Lexicon, LexiconError> {
        if bytes.len() < MAGIC.len() || &bytes[..MAGIC.len()] != MAGIC {
            return Err(LexiconError::BadMagic);
        }
        let mut header = Bytes {
            bytes,
            at: MAGIC.len(),
        };
        let mut version = [0u8; 4];
        version.copy_from_slice(header.take(4, "the version")?);
        let version = u32::from_le_bytes(version);
        if version != FORMAT_VERSION {
            return Err(LexiconError::UnsupportedVersion(version));
        }
        if u32::try_from(bytes.len()).is_err() {
            return corrupt("the file is larger than a lexicon can be");
        }
        if header.left() < 8 {
            return corrupt("the file ends before its checksum");
        }
        let (body, sum) = bytes.split_at(bytes.len() - 8);
        let mut stored = [0u8; 8];
        stored.copy_from_slice(sum);
        if checksum(body) != u64::from_le_bytes(stored) {
            return corrupt("the checksum does not match, so bytes were changed or cut off");
        }
        Lexicon::parse(&body[header.at..])
    }

    /// Reads everything between the version and the checksum.
    fn parse(body: &[u8]) -> Result<Lexicon, LexiconError> {
        let mut file = Bytes { bytes: body, at: 0 };
        let words = file.count(WORD_BYTES, "the number of words")?;
        let totals = Totals {
            formal: file.varint("the formal token total")?,
            casual: file.varint("the casual token total")?,
        };
        let sentences = Totals {
            formal: file.varint("the formal sentence total")?,
            casual: file.varint("the casual sentence total")?,
        };

        let mut text = String::new();
        let mut text_start = vec![0u32];
        let mut counts = Vec::with_capacity(words as usize);
        let mut reading_start = vec![0u32];
        let mut syl_start = vec![0u32];
        let mut syls = Vec::new();
        let mut tones = Vec::new();
        let mut penalties = Vec::new();
        let mut last_text: &[u8] = &[];
        for _ in 0..words {
            let length = file.small("a word's length")?;
            let raw = file.take(length as usize, "a word's text")?;
            let Ok(word) = core::str::from_utf8(raw) else {
                return corrupt("a word's text is not UTF-8");
            };
            if raw <= last_text {
                return corrupt("the words are not in ascending order, or one is empty");
            }
            last_text = raw;
            text.push_str(word);
            text_start.push(text.len() as u32);
            counts.push(Counts {
                formal: file.small("a word's formal count")?,
                casual: file.small("a word's casual count")?,
            });

            let readings = file.count(READING_BYTES, "a word's number of readings")?;
            if readings == 0 {
                return corrupt("a word has no reading");
            }
            for _ in 0..readings {
                let length = file.count(3, "a reading's number of syllables")?;
                if length == 0 {
                    return corrupt("a reading has no syllable");
                }
                let packed = file.take(length as usize * 2, "a reading's syllables")?;
                for &pair in packed.as_chunks::<2>().0 {
                    let Some(syl) = Syl::from_bits(u16::from_le_bytes(pair)) else {
                        return corrupt("a syllable has a sound that does not exist");
                    };
                    syls.push(syl);
                }
                for &id in file.take(length as usize, "a reading's tones")? {
                    let Some(tone) = Tone::from_id(id) else {
                        return corrupt("a syllable has a tone that does not exist");
                    };
                    tones.push(tone);
                }
                syl_start.push(syls.len() as u32);
                let mut penalty = [0u8; 4];
                penalty.copy_from_slice(file.take(4, "a reading's penalty")?);
                let penalty = f32::from_le_bytes(penalty);
                if !penalty.is_finite() || penalty < 0.0 {
                    return corrupt("a reading's penalty is not a cost");
                }
                penalties.push(penalty);
            }
            reading_start.push(penalties.len() as u32);
        }

        let rows = file.count(1 + PAIR_BYTES, "the number of pair rows")?;
        let mut row_start = Vec::with_capacity(words as usize + 2);
        let mut pair_next = Vec::new();
        let mut pair_counts = Vec::new();
        let mut after_prev = 0u64;
        for _ in 0..rows {
            let prev = after_prev.checked_add(file.varint("a pair's first word")?);
            let Some(prev) = prev.filter(|&prev| prev <= u64::from(words)) else {
                return corrupt("a pair's first word is not in the word list");
            };
            after_prev = prev + 1;
            row_start.resize(prev as usize + 1, pair_next.len() as u32);
            let entries = file.count(PAIR_BYTES, "a row's number of pairs")?;
            if entries == 0 {
                return corrupt("a pair row is empty");
            }
            let mut after_next = 0u64;
            for _ in 0..entries {
                let next = after_next.checked_add(file.varint("a pair's second word")?);
                let Some(next) = next.filter(|&next| next <= u64::from(words)) else {
                    return corrupt("a pair's second word is not in the word list");
                };
                after_next = next + 1;
                pair_next.push(next as u32);
                pair_counts.push(Counts {
                    formal: file.small("a pair's formal count")?,
                    casual: file.small("a pair's casual count")?,
                });
            }
        }
        row_start.resize(words as usize + 2, pair_next.len() as u32);
        if file.left() != 0 {
            return corrupt("there are bytes after the last pair");
        }

        let clip = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
        let mut contexts: Vec<Counts> = counts.clone();
        contexts.push(Counts {
            formal: clip(sentences.formal),
            casual: clip(sentences.casual),
        });
        for (word, context) in contexts.iter_mut().enumerate() {
            let row = row_start[word] as usize..row_start[word + 1] as usize;
            let mut seen = Totals::default();
            for pair in &pair_counts[row] {
                seen.formal += u64::from(pair.formal);
                seen.casual += u64::from(pair.casual);
            }
            context.formal = context.formal.max(clip(seen.formal));
            context.casual = context.casual.max(clip(seen.casual));
        }

        let sounds = SoundIndex::build(&reading_start, &syl_start, &syls, &penalties);
        Ok(Lexicon {
            text,
            text_start,
            counts,
            reading_start,
            syl_start,
            syls,
            tones,
            penalties,
            row_start,
            pair_next,
            pair_counts,
            contexts,
            totals,
            sentences,
            sounds,
        })
    }

    /// The number of words.
    pub fn len(&self) -> usize {
        self.counts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The id of a Thai word, if it is in the lexicon.
    pub fn find(&self, thai: &str) -> Option<WordId> {
        let (mut low, mut high) = (0, self.len());
        while low < high {
            let middle = low + (high - low) / 2;
            match self
                .text(WordId(middle as u32))
                .as_bytes()
                .cmp(thai.as_bytes())
            {
                core::cmp::Ordering::Less => low = middle + 1,
                core::cmp::Ordering::Greater => high = middle,
                core::cmp::Ordering::Equal => return Some(WordId(middle as u32)),
            }
        }
        None
    }

    /// The Thai text of a word. Empty for an id this lexicon does not have.
    pub fn text(&self, word: WordId) -> &str {
        let word = word.0 as usize;
        if word >= self.len() {
            return "";
        }
        &self.text[self.text_start[word] as usize..self.text_start[word + 1] as usize]
    }

    /// How often a word was seen. Zero for an id this lexicon does not have.
    pub fn counts(&self, word: WordId) -> Counts {
        self.counts
            .get(word.0 as usize)
            .copied()
            .unwrap_or_default()
    }

    /// The ways a word is said, in the order they were added: syllables, the tone of each,
    /// and the penalty.
    pub fn readings(&self, word: WordId) -> impl Iterator<Item = (&[Syl], &[Tone], f32)> {
        let word = word.0 as usize;
        let range = if word < self.len() {
            self.reading_start[word]..self.reading_start[word + 1]
        } else {
            0..0
        };
        range.map(|reading| {
            (
                self.reading_syls(reading),
                self.reading_tones(reading),
                self.penalties[reading as usize],
            )
        })
    }

    /// The numbers of a word's readings, for `reading_syls`. Empty for an id this lexicon
    /// does not have.
    pub fn reading_numbers(&self, word: WordId) -> core::ops::Range<u32> {
        let word = word.0 as usize;
        if word < self.len() {
            self.reading_start[word]..self.reading_start[word + 1]
        } else {
            0..0
        }
    }

    /// The penalty of the reading with this number. 0 for a number this lexicon does not
    /// have.
    pub fn reading_penalty(&self, reading: u32) -> f32 {
        self.penalties.get(reading as usize).copied().unwrap_or(0.0)
    }

    /// The number of readings over all words.
    pub fn reading_count(&self) -> usize {
        self.penalties.len()
    }

    /// The syllables of the reading with this number, as `Sounding::reading` gives it. Empty
    /// for a number this lexicon does not have.
    pub fn reading_syls(&self, reading: u32) -> &[Syl] {
        let reading = reading as usize;
        if reading >= self.penalties.len() {
            return &[];
        }
        &self.syls[self.syl_start[reading] as usize..self.syl_start[reading + 1] as usize]
    }

    /// The tone of each syllable of the reading with this number, in the order of
    /// `reading_syls`. Empty for a number this lexicon does not have.
    pub fn reading_tones(&self, reading: u32) -> &[Tone] {
        let reading = reading as usize;
        if reading >= self.penalties.len() {
            return &[];
        }
        &self.tones[self.syl_start[reading] as usize..self.syl_start[reading + 1] as usize]
    }

    /// The number of word tokens each register's counts were taken from.
    pub fn totals(&self) -> Totals {
        self.totals
    }

    /// The number of sentences each register's counts were taken from.
    pub fn sentences(&self) -> Totals {
        self.sentences
    }

    /// The number of word pairs with a count, boundary pairs included.
    pub fn pair_count(&self) -> usize {
        self.pair_next.len()
    }

    /// How often `next` was seen directly after `prev`. `None` is the sentence boundary, as in
    /// `LexiconBuilder::add_bigram`. Zero when the pair was not seen or an id is unknown.
    pub fn pair(&self, prev: Option<WordId>, next: Option<WordId>) -> Counts {
        let id = |word: Option<WordId>| word.map_or(self.boundary(), |word| word.0);
        self.pair_by_id(id(prev), id(next)).unwrap_or_default()
    }

    /// The index from sound sequences to the words said that way.
    pub fn sounds(&self) -> &SoundIndex {
        &self.sounds
    }

    /// The id that stands for the sentence boundary in `pair_by_id` and `context`: one past
    /// the last word.
    pub(crate) fn boundary(&self) -> u32 {
        self.len() as u32
    }

    /// `pair` by raw id, with the boundary as `boundary()`. `None` when the pair was not seen.
    pub(crate) fn pair_by_id(&self, prev: u32, next: u32) -> Option<Counts> {
        let prev = prev as usize;
        if prev >= self.row_start.len().saturating_sub(1) {
            return None;
        }
        let row = self.row_start[prev] as usize..self.row_start[prev + 1] as usize;
        let found = self.pair_next[row.clone()].binary_search(&next).ok()?;
        Some(self.pair_counts[row.start + found])
    }

    /// What a pair count after this word (or after the boundary) is divided by to give a
    /// probability: the word's own count, or the sum of its pair counts if that is larger.
    pub(crate) fn context(&self, prev: u32) -> Counts {
        self.contexts
            .get(prev as usize)
            .copied()
            .unwrap_or_default()
    }

    /// A word's counts by raw id, with the sentence totals for the boundary.
    pub(crate) fn counts_by_id(&self, word: u32) -> Counts {
        if word == self.boundary() {
            let clip = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
            return Counts {
                formal: clip(self.sentences.formal),
                casual: clip(self.sentences.casual),
            };
        }
        self.counts(WordId(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::phon::{Coda, Glide, Onset, Vowel};

    fn syl(onset: Onset, vowel: Vowel, long: bool, coda: Coda) -> Syl {
        Syl::new(onset, Glide::None, vowel, long, coda)
    }

    fn reading(syls: &[Syl], penalty: f32) -> TonedReading {
        TonedReading {
            syls: syls.to_vec(),
            tones: (0..syls.len())
                .map(|at| Tone::ALL[at % Tone::COUNT])
                .collect(),
            penalty,
        }
    }

    fn sample() -> Vec<u8> {
        let kon = syl(Onset::Kh, Vowel::O, false, Coda::N);
        let di = syl(Onset::D, Vowel::I, true, Coda::None);
        let mai = syl(Onset::M, Vowel::A, false, Coda::Y);
        let mut builder = LexiconBuilder::new();
        builder.set_totals(1_000, 300);
        let khon = builder.add_word("คน", 90, 40, &[reading(&[kon], 0.0)]);
        let dee = builder.add_word("ดี", 70, 30, &[reading(&[di], 0.0)]);
        let khondee = builder.add_word(
            "คนดี",
            5,
            1,
            &[reading(&[kon, di], 0.0), reading(&[kon, mai, di], 1.5)],
        );
        let mai = builder.add_word("ไหม", 20, 25, &[reading(&[mai], 0.25)]);
        builder.add_bigram(khon, dee, 12, 3);
        builder.add_bigram(None, khon, 9, 2);
        builder.add_bigram(mai, None, 6, 11);
        builder.add_bigram(khondee, mai, 0, 1);
        builder.build()
    }

    /// Recomputes the checksum of a changed file, so the reader's own checks are what is
    /// tested and not the checksum.
    fn reseal(bytes: &mut [u8]) {
        let body = bytes.len() - 8;
        let sum = checksum(&bytes[..body]);
        bytes[body..].copy_from_slice(&sum.to_le_bytes());
    }

    /// Calls every accessor a decoder uses, with ids in and out of range.
    fn touch_everything(lexicon: &Lexicon) {
        for id in 0..lexicon.len() as u32 + 3 {
            let word = WordId(id);
            let text = lexicon.text(word).to_string();
            if (id as usize) < lexicon.len() {
                assert_eq!(lexicon.find(&text), Some(word));
            }
            let _ = lexicon.counts(word);
            let _ = lexicon.counts_by_id(id);
            let _ = lexicon.context(id);
            assert_eq!(
                lexicon.readings(word).count() > 0,
                (id as usize) < lexicon.len()
            );
            for next in 0..lexicon.len() as u32 + 3 {
                let _ = lexicon.pair_by_id(id, next);
            }
        }
        let sounds = lexicon.sounds();
        let mut pending = vec![sounds.root()];
        let mut soundings = 0;
        while let Some(node) = pending.pop() {
            for sounding in sounds.soundings(node) {
                assert!(!lexicon.reading_syls(sounding.reading).is_empty());
                assert_eq!(
                    lexicon.reading_tones(sounding.reading).len(),
                    lexicon.reading_syls(sounding.reading).len()
                );
                assert!(!lexicon.text(sounding.word).is_empty());
                soundings += 1;
            }
            for (position, &syl) in sounds.children(node).iter().enumerate() {
                assert_eq!(sounds.find(node, syl), Some(sounds.child(node, position)));
                pending.push(sounds.child(node, position));
            }
        }
        assert_eq!(soundings, lexicon.reading_count());
    }

    #[test]
    fn a_sealed_file_with_any_one_byte_changed_is_read_or_refused_without_a_panic() {
        let good = sample();
        let mut refused = 0;
        for at in MAGIC.len() + 4..good.len() - 8 {
            for change in [1u8, 0x80, 0xff] {
                let mut bytes = good.clone();
                bytes[at] ^= change;
                reseal(&mut bytes);
                match Lexicon::from_bytes(&bytes) {
                    Ok(lexicon) => touch_everything(&lexicon),
                    Err(LexiconError::Corrupt(_)) => refused += 1,
                    Err(other) => panic!("byte {at} changed by {change:#x} gave {other:?}"),
                }
            }
        }
        assert!(
            refused > 0,
            "no change was caught by the reader's own checks"
        );
    }

    #[test]
    fn a_tone_id_above_the_last_tone_is_refused() {
        // Two files that differ only in the tone of one syllable: the first byte that differs
        // is that tone.
        let one = |tone: Tone| {
            let kon = syl(Onset::Kh, Vowel::O, false, Coda::N);
            let mut builder = LexiconBuilder::new();
            builder.set_totals(10, 10);
            let reading = TonedReading {
                syls: vec![kon],
                tones: vec![tone],
                penalty: 0.0,
            };
            builder.add_word("คน", 9, 9, &[reading]);
            builder.build()
        };
        let (mid, rising) = (one(Tone::Mid), one(Tone::Rising));
        let body = mid.len() - 8;
        let at = (0..body)
            .find(|&at| mid[at] != rising[at])
            .expect("the tone is stored");
        assert_eq!((mid[at], rising[at]), (Tone::Mid.id(), Tone::Rising.id()));
        assert!(Lexicon::from_bytes(&rising).is_ok());
        for id in [Tone::COUNT as u8, 0x7f, 0xff] {
            let mut bytes = mid.clone();
            bytes[at] = id;
            reseal(&mut bytes);
            assert_eq!(
                Lexicon::from_bytes(&bytes).err(),
                Some(LexiconError::Corrupt(
                    "a syllable has a tone that does not exist".into()
                )),
                "tone id {id}"
            );
        }
    }

    #[test]
    fn a_sealed_file_cut_anywhere_is_refused() {
        let good = sample();
        for length in MAGIC.len() + 4..good.len() - 8 {
            let mut bytes = good[..length].to_vec();
            bytes.extend_from_slice(&[0; 8]);
            reseal(&mut bytes);
            assert!(
                matches!(Lexicon::from_bytes(&bytes), Err(LexiconError::Corrupt(_))),
                "a body of {length} bytes was accepted"
            );
        }
    }

    #[test]
    fn counts_that_ask_for_more_than_the_file_holds_are_refused() {
        // Version, then a word count of four thousand million with nothing after it.
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
        put_varint(&mut bytes, 4_000_000_000);
        bytes.extend_from_slice(&[0; 8]);
        reseal(&mut bytes);
        assert_eq!(
            Lexicon::from_bytes(&bytes).err(),
            Some(LexiconError::Corrupt(
                "the number of words is more than the file holds".into()
            ))
        );
    }

    /// A sealed file of one word, ก, whose pair rows are `rows`: the bytes of the pair
    /// section after its row count, which is `count`.
    fn one_word_with_pair_rows(count: u64, rows: &[u64]) -> Vec<u8> {
        let mut builder = LexiconBuilder::new();
        let ko = syl(Onset::K, Vowel::O, true, Coda::None);
        builder.add_word("ก", 1, 1, &[reading(&[ko], 0.0)]);
        let mut bytes = builder.build();
        // With no pairs the body ends in a row count of zero, one byte.
        let body = bytes.len() - 8;
        assert_eq!(bytes[body - 1], 0);
        bytes.truncate(body - 1);
        put_varint(&mut bytes, count);
        for &number in rows {
            put_varint(&mut bytes, number);
        }
        bytes.extend_from_slice(&[0; 8]);
        reseal(&mut bytes);
        bytes
    }

    #[test]
    fn a_pair_id_that_would_overflow_is_refused() {
        // Each row: first word (after the last), entries, then per entry the second word
        // (after the last) and two counts.
        let good = one_word_with_pair_rows(2, &[0, 1, 0, 1, 1, 0, 1, 0, 1, 1]);
        let lexicon = Lexicon::from_bytes(&good).expect("two rows, (ก, ก) and (boundary, ก)");
        assert_eq!(
            lexicon.pair_by_id(1, 0),
            Some(Counts {
                formal: 1,
                casual: 1
            })
        );
        // The second row's first word, u64::MAX after the first row's.
        let first = one_word_with_pair_rows(2, &[0, 1, 0, 1, 1, u64::MAX, 1, 0, 1, 1]);
        assert_eq!(
            Lexicon::from_bytes(&first).err(),
            Some(LexiconError::Corrupt(
                "a pair's first word is not in the word list".into()
            ))
        );
        // A row's second entry, u64::MAX after its first.
        let second = one_word_with_pair_rows(1, &[0, 2, 0, 1, 1, u64::MAX, 1, 1]);
        assert_eq!(
            Lexicon::from_bytes(&second).err(),
            Some(LexiconError::Corrupt(
                "a pair's second word is not in the word list".into()
            ))
        );
    }

    #[test]
    fn a_number_longer_than_ten_bytes_is_refused() {
        let mut file = Bytes {
            bytes: &[0xff; 11],
            at: 0,
        };
        assert!(file.varint("a number").is_err());
        let mut file = Bytes {
            bytes: &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01],
            at: 0,
        };
        assert_eq!(file.varint("a number"), Ok(u64::MAX));
    }

    #[test]
    fn the_checksum_tells_apart_files_that_differ_in_one_byte() {
        let good = sample();
        let sum = checksum(&good);
        for at in 0..good.len() {
            let mut bytes = good.clone();
            bytes[at] ^= 0x10;
            assert_ne!(checksum(&bytes), sum, "byte {at}");
        }
        assert_ne!(checksum(&good[..good.len() - 1]), sum);
    }

    #[test]
    fn the_sample_reads_back_whole() {
        let lexicon = Lexicon::from_bytes(&sample()).expect("the sample is a lexicon");
        touch_everything(&lexicon);
    }
}
