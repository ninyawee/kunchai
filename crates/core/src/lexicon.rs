//! The lexicon: Thai words, how each is said, and how often each is used alone and after
//! another word. See docs/spec.md, "Lexicon".
//!
//! A lexicon is built once by `LexiconBuilder` (in `kunchai-lexgen`, or in a test) into bytes,
//! and read back by `Lexicon::from_bytes`. The byte format belongs to this module alone.

use crate::phon::Reading;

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
                "lexicon format version {v} is not supported by this build"
            ),
            LexiconError::Corrupt(what) => write!(f, "lexicon file is damaged: {what}"),
        }
    }
}

impl core::error::Error for LexiconError {}

/// Collects words and counts, then writes the lexicon bytes.
///
/// Counts come from two registers: `formal` (edited text) and `casual` (chat and social
/// posts). They are stored apart so the decoder can weigh them, not blended here.
#[derive(Default)]
pub struct LexiconBuilder {}

impl LexiconBuilder {
    pub fn new() -> LexiconBuilder {
        LexiconBuilder::default()
    }

    /// The number of word tokens each register's counts were taken from, so counts can be
    /// turned into probabilities.
    pub fn set_totals(&mut self, _formal_tokens: u64, _casual_tokens: u64) {
        unimplemented!("docs/spec.md, Lexicon")
    }

    /// Adds a word. Adding a word that is already there adds its counts and merges its
    /// readings (same syllables keep the lower penalty) and returns the same id.
    /// A word with no reading cannot be typed and is refused: returns `None`.
    pub fn add_word(
        &mut self,
        _thai: &str,
        _formal: u32,
        _casual: u32,
        _readings: &[Reading],
    ) -> Option<WordId> {
        unimplemented!("docs/spec.md, Lexicon")
    }

    /// Counts for `next` directly after `prev`. `None` stands for a sentence boundary: before
    /// the first word (`prev`) or after the last (`next`). Repeated pairs add up.
    pub fn add_bigram(
        &mut self,
        _prev: Option<WordId>,
        _next: Option<WordId>,
        _formal: u32,
        _casual: u32,
    ) {
        unimplemented!("docs/spec.md, Lexicon")
    }

    /// Writes the lexicon. The same inputs in the same order give the same bytes.
    pub fn build(self) -> Vec<u8> {
        unimplemented!("docs/spec.md, Lexicon")
    }
}

/// A read-only lexicon.
pub struct Lexicon {}

impl Lexicon {
    /// Reads bytes written by `LexiconBuilder::build`. Never panics on bad input.
    pub fn from_bytes(_bytes: &[u8]) -> Result<Lexicon, LexiconError> {
        Err(LexiconError::Corrupt(
            "this build has no lexicon reader yet".into(),
        ))
    }

    /// The number of words.
    pub fn len(&self) -> usize {
        0
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The id of a Thai word, if it is in the lexicon.
    pub fn find(&self, _thai: &str) -> Option<WordId> {
        None
    }

    /// The Thai text of a word.
    pub fn text(&self, _word: WordId) -> &str {
        ""
    }
}
