//! Shared by the decoder's and the lexicon's tests: a way to write syllables that reads like
//! sounds, and a short way to build a small lexicon and an engine over it.
//!
//! Sounds are written close to IPA, syllables separated by dots: `khon`, `a.na:.khot`.
//! First consonants: `k kh ng c ch s y d t th n b p ph f m r l w h`, or nothing (`c` is จ,
//! `ch` is ช). A cluster adds `r`, `l` or `w`. Vowels: `a i ue u e ae o oo oe` and the
//! diphthongs `ia uea ua` (`ue` is อึ, `ae` is แอ, `oo` is ออ, `oe` is เออ); `:` after the
//! vowel makes it long. Finals: `k t p n m ng y w`. A digit at the end of a syllable is its
//! tone, as a user types it (0 mid, 1 low, 2 falling, 3 high, 4 rising): `ma:4` is หมา. A
//! syllable with no digit is said mid.

#![allow(dead_code)]

pub mod made;

use kunchai_core::convert::{Candidate, Conversion, Convert, LeftContext};
use kunchai_core::engine::Engine;
use kunchai_core::lexicon::{LexiconBuilder, WordId};
use kunchai_core::phon::{Coda, Glide, Onset, Syl, Tone, TonedReading, Vowel};
use std::collections::BTreeMap;

const ONSETS: &[(&str, Onset)] = &[
    ("kh", Onset::Kh),
    ("ng", Onset::Ng),
    ("ch", Onset::Ch),
    ("th", Onset::Th),
    ("ph", Onset::Ph),
    ("k", Onset::K),
    ("c", Onset::C),
    ("s", Onset::S),
    ("y", Onset::Y),
    ("d", Onset::D),
    ("t", Onset::T),
    ("n", Onset::N),
    ("b", Onset::B),
    ("p", Onset::P),
    ("f", Onset::F),
    ("m", Onset::M),
    ("r", Onset::R),
    ("l", Onset::L),
    ("w", Onset::W),
    ("h", Onset::H),
    ("", Onset::None),
];

const GLIDES: &[(&str, Glide)] = &[("r", Glide::R), ("l", Glide::L), ("w", Glide::W)];

const VOWELS: &[(&str, Vowel)] = &[
    ("uea", Vowel::Uea),
    ("ia", Vowel::Ia),
    ("ua", Vowel::Ua),
    ("ue", Vowel::Ue),
    ("ae", Vowel::Ae),
    ("oo", Vowel::Oo),
    ("oe", Vowel::Oe),
    ("a", Vowel::A),
    ("i", Vowel::I),
    ("u", Vowel::U),
    ("e", Vowel::E),
    ("o", Vowel::O),
];

const CODAS: &[(&str, Coda)] = &[
    ("", Coda::None),
    ("k", Coda::K),
    ("t", Coda::T),
    ("p", Coda::P),
    ("n", Coda::N),
    ("m", Coda::M),
    ("ng", Coda::Ng),
    ("y", Coda::Y),
    ("w", Coda::W),
];

/// Takes the first entry of `table` that `text` starts with, and the rest of `text`.
fn take<'t, T: Copy>(table: &[(&str, T)], text: &'t str) -> Option<(T, &'t str)> {
    table
        .iter()
        .find_map(|&(written, value)| Some((value, text.strip_prefix(written)?)))
}

fn syl(written: &str) -> (Syl, Tone) {
    let (written, tone) = match written.as_bytes().last() {
        Some(digit @ b'0'..=b'9') => (
            &written[..written.len() - 1],
            Tone::from_id(digit - b'0')
                .unwrap_or_else(|| panic!("no tone {} in the syllable `{written}`", digit - b'0')),
        ),
        _ => (written, Tone::Mid),
    };
    let (onset, rest) = take(ONSETS, written).expect("the empty onset always matches");
    let (glide, rest) = match take(GLIDES, rest) {
        Some((glide, after)) if onset != Onset::None && take(VOWELS, after).is_some() => {
            (glide, after)
        }
        _ => (Glide::None, rest),
    };
    let (vowel, rest) =
        take(VOWELS, rest).unwrap_or_else(|| panic!("no vowel in the syllable `{written}`"));
    let (long, rest) = match rest.strip_prefix(':') {
        Some(after) => (true, after),
        None => (false, rest),
    };
    let coda = CODAS
        .iter()
        .find(|(ending, _)| *ending == rest)
        .unwrap_or_else(|| panic!("`{rest}` is not a final, in the syllable `{written}`"))
        .1;
    (Syl::new(onset, glide, vowel, long, coda), tone)
}

/// The syllables written in `sounds`: see the module note.
pub fn syls(sounds: &str) -> Vec<Syl> {
    sounds.split('.').map(|written| syl(written).0).collect()
}

/// The tone of each syllable written in `sounds`.
pub fn tones(sounds: &str) -> Vec<Tone> {
    sounds.split('.').map(|written| syl(written).1).collect()
}

/// A reading of `sounds` with no penalty.
pub fn reading(sounds: &str) -> TonedReading {
    reading_with(sounds, 0.0)
}

/// A reading of `sounds` with a penalty.
pub fn reading_with(sounds: &str, penalty: f32) -> TonedReading {
    TonedReading {
        syls: syls(sounds),
        tones: tones(sounds),
        penalty,
    }
}

/// A small lexicon in the making. Words are named by their Thai text.
pub struct Lex {
    builder: LexiconBuilder,
    ids: BTreeMap<String, WordId>,
}

impl Default for Lex {
    fn default() -> Lex {
        Lex::new()
    }
}

impl Lex {
    /// An empty lexicon whose formal register holds 10,000 word tokens in 1,000 sentences,
    /// so that a count of 100 is one word in a hundred.
    pub fn new() -> Lex {
        let mut builder = LexiconBuilder::new();
        builder.set_totals(10_000, 0);
        builder.set_sentences(1_000, 0);
        Lex {
            builder,
            ids: BTreeMap::new(),
        }
    }

    /// Adds a word said as `sounds`, seen `count` times in formal text. Adding the same word
    /// again adds a reading.
    pub fn word(self, thai: &str, sounds: &str, count: u32) -> Lex {
        self.word_with(thai, sounds, count, 0, 0.0)
    }

    /// Adds a word with its counts in both registers and a penalty on the reading.
    pub fn word_with(
        mut self,
        thai: &str,
        sounds: &str,
        formal: u32,
        casual: u32,
        penalty: f32,
    ) -> Lex {
        let reading = reading_with(sounds, penalty);
        let id = self
            .builder
            .add_word(thai, formal, casual, &[reading])
            .unwrap_or_else(|| panic!("the builder refused `{thai}`"));
        self.ids.insert(thai.to_string(), id);
        self
    }

    /// Says `next` was seen `count` times directly after `prev`, in formal text. `^` is the
    /// start of a sentence and `$` its end.
    pub fn pair(mut self, prev: &str, next: &str, count: u32) -> Lex {
        let (prev, next) = (self.id(prev, "^"), self.id(next, "$"));
        self.builder.add_bigram(prev, next, count, 0);
        self
    }

    fn id(&self, thai: &str, boundary: &str) -> Option<WordId> {
        if thai == boundary {
            return None;
        }
        let id = self.ids.get(thai);
        Some(*id.unwrap_or_else(|| panic!("`{thai}` is in a pair before it is a word")))
    }

    /// The token and sentence totals of the casual register, when a test gives casual counts.
    pub fn casual_totals(mut self, tokens: u64, sentences: u64) -> Lex {
        self.builder.set_totals(10_000, tokens);
        self.builder.set_sentences(1_000, sentences);
        self
    }

    pub fn bytes(self) -> Vec<u8> {
        self.builder.build()
    }

    pub fn engine(self) -> Engine {
        Engine::new(&self.bytes()).expect("the builder writes what the reader reads")
    }
}

/// Converts with nothing known about what came before.
pub fn convert(engine: &Engine, latin: &str) -> Conversion {
    engine.convert(latin, &LeftContext::default())
}

/// The texts of the readings of the whole buffer, best first.
pub fn full(engine: &Engine, latin: &str) -> Vec<String> {
    texts(&convert(engine, latin).full)
}

/// The best reading of the whole buffer, or `""` when there is none.
pub fn first(engine: &Engine, latin: &str) -> String {
    full(engine, latin).into_iter().next().unwrap_or_default()
}

pub fn texts(candidates: &[Candidate]) -> Vec<String> {
    candidates.iter().map(|c| c.text.clone()).collect()
}

/// The left context after committing `word`.
pub fn after(word: &str) -> LeftContext {
    LeftContext {
        last_word: Some(word.to_string()),
        at_start: false,
    }
}

/// The left context at the start of a sentence.
pub fn at_start() -> LeftContext {
    LeftContext {
        last_word: None,
        at_start: true,
    }
}
