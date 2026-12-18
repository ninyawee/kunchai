//! The seam between ranking and presentation.
//!
//! An engine turns a Latin buffer into ranked candidates (`Convert`); a session decides which
//! of them the user sees and what each key does. The session never ranks and the engine never
//! pages, so the fcitx5 addon, the command line and the tests can each swap one side.

use crate::prelude::*;
use core::ops::Range;

/// One word of a candidate, and the bytes of the Latin buffer it was read from.
#[derive(Clone, PartialEq, Debug)]
pub struct CandidateWord {
    pub text: String,
    pub latin: Range<usize>,
}

/// One thing the user can commit.
#[derive(Clone, PartialEq, Debug)]
pub struct Candidate {
    /// What is committed.
    pub text: String,
    /// How many bytes of the buffer, from its start, this candidate uses up. A candidate that
    /// uses less than the whole buffer leaves the rest to keep composing.
    pub latin_len: usize,
    /// The words of `text` in order. Empty for the raw Latin candidate.
    pub words: Vec<CandidateWord>,
    /// Lower is better. Comparable only between candidates of one conversion.
    pub cost: f32,
}

/// Everything an engine offers for one buffer.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Conversion {
    /// Readings of the whole buffer, best first, no two with the same text.
    pub full: Vec<Candidate>,
    /// Readings of a leading part of the buffer as one word, none repeating a text in `full`,
    /// at most [`PREFIX_LIMIT`](crate::decode::PREFIX_LIMIT). Words that begin a reading of
    /// the whole buffer come first, in order of the cost of the best such reading at the
    /// length they are read at, which is then their `cost`: the first word of the best
    /// reading leads. Words that begin no reading of the whole buffer come last, in order of
    /// their own cost. A word readable at two lengths is listed once, at its better place,
    /// except that one whose two lengths differ by a trailing `h` or `r` is listed at the
    /// shorter, so that the letter starts the next word, unless the first reading of the whole
    /// buffer reads it at the longer (see `decode::STARTS_THE_NEXT_WORD`).
    pub prefix: Vec<Candidate>,
    /// Readings of the whole buffer whose last word is a lexicon word the user has not
    /// finished typing, best first, at most
    /// [`COMPLETION_LIMIT`](crate::decode::COMPLETION_LIMIT), none repeating a text in
    /// `full` or `prefix`. Each uses the whole buffer. Their costs compare with those of
    /// `full`. See docs/spec.md, "Decoder".
    pub completions: Vec<Candidate>,
    /// True when the first of `completions` was picked at least twice for its letters after
    /// the same word: it is then shown before the readings of `full`.
    pub completion_first: bool,
}

impl Conversion {
    /// Whether the first row shown is the first completion: when it was picked twice there
    /// (`completion_first`), or when no reading spells every letter.
    pub fn completion_leads(&self) -> bool {
        !self.completions.is_empty() && (self.completion_first || self.full.is_empty())
    }

    /// The row shown first: the first completion when `completion_leads`, otherwise the
    /// first reading of `full`.
    pub fn first(&self) -> Option<&Candidate> {
        match self.completion_leads() {
            true => self.completions.first(),
            false => self.full.first(),
        }
    }
}

/// What was committed just before the buffer, as far as the session knows.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LeftContext {
    /// The last word committed in this run of typing. `None` at the start of a sentence, after
    /// a reset, or when the session cannot know.
    pub last_word: Option<String>,
    /// True when the buffer is known to start a sentence or a line.
    pub at_start: bool,
}

/// An engine: ranks readings of a Latin buffer and learns from what the user picks.
pub trait Convert {
    /// Ranks readings of `latin`, which is ASCII letters, apostrophes and tone digits (`0`
    /// to `4`, each right after a letter: the tone the syllable that ends there is said
    /// with), at most [`MAX_BUFFER`] bytes, in the case the user typed.
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion;

    /// Tells the engine the user deliberately chose `picked` for the buffer `latin`, typed
    /// after `left`, when the engine's own first choice was `over` (`None` when there was no
    /// other reading). `latin` is the whole buffer, also when `picked` covers only its start,
    /// and `left` is the context the buffer was converted with. It is not called when the
    /// user simply accepts the first reading: agreeing with the engine teaches it nothing.
    /// The engine remembers only the words of `picked` that `over` does not have on the same
    /// letters.
    fn learn(
        &mut self,
        latin: &str,
        left: &LeftContext,
        picked: &Candidate,
        over: Option<&Candidate>,
    );

    /// What the engine has learned, as text the host stores and hands back to
    /// `import_memory`. Empty when there is nothing to keep.
    fn export_memory(&self) -> String {
        String::new()
    }

    /// Restores what `export_memory` produced. Lines it cannot read are skipped.
    fn import_memory(&mut self, _text: &str) {}
}

/// The longest buffer a session builds and an engine must accept, in bytes.
pub const MAX_BUFFER: usize = 64;
