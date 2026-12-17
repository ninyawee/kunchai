//! The real engine: a lexicon, the decoder's weights and the user's memory, behind `Convert`.
//! See docs/spec.md, "Decoder".

use crate::convert::{Candidate, CandidateWord, Conversion, Convert, LeftContext};
use crate::decode::{Costs, Decoder, Explanation, Weights};
use crate::latin::SpellingTable;
use crate::lexicon::{Lexicon, LexiconError};
use crate::memory::UserMemory;

/// Turns typed Latin into ranked Thai with a lexicon, and learns from what the user picks.
pub struct Engine {
    lexicon: Lexicon,
    table: SpellingTable,
    weights: Weights,
    costs: Costs,
    memory: UserMemory,
}

impl Engine {
    /// Builds an engine over lexicon bytes (the contents of `lexicon.bin`), with the default
    /// weights and an empty memory.
    pub fn new(lexicon_bytes: &[u8]) -> Result<Engine, LexiconError> {
        Engine::with_weights(lexicon_bytes, Weights::default())
    }

    /// Builds an engine over lexicon bytes with the given weights.
    pub fn with_weights(lexicon_bytes: &[u8], weights: Weights) -> Result<Engine, LexiconError> {
        Ok(Engine::from_lexicon(
            Lexicon::from_bytes(lexicon_bytes)?,
            weights,
        ))
    }

    /// Builds an engine over a lexicon that is already read.
    pub fn from_lexicon(lexicon: Lexicon, weights: Weights) -> Engine {
        Engine {
            costs: Costs::new(&lexicon, &weights),
            lexicon,
            table: SpellingTable::new(),
            weights,
            memory: UserMemory::new(),
        }
    }

    /// The weights in use.
    pub fn weights(&self) -> &Weights {
        &self.weights
    }

    /// Replaces the weights. The lexicon and the memory stay as they are.
    pub fn set_weights(&mut self, weights: Weights) {
        self.costs = Costs::new(&self.lexicon, &weights);
        self.weights = weights;
    }

    /// The lexicon the engine ranks with.
    pub fn lexicon(&self) -> &Lexicon {
        &self.lexicon
    }

    /// What the engine remembers of the user's picks.
    pub fn memory(&self) -> &UserMemory {
        &self.memory
    }

    /// The best reading of the whole buffer with its cost taken apart word by word: the
    /// first candidate `convert` would give before the user's settled favourite is moved up.
    /// `None` when nothing covers the buffer.
    pub fn explain(&self, latin: &str, left: &LeftContext) -> Option<Explanation> {
        self.decoder().explain(latin, left, None)
    }

    /// The cheapest way the buffer spells exactly `thai`, with its cost taken apart, whether
    /// or not `convert` would list it. `None` when the buffer cannot spell it. Compared with
    /// `explain`, this shows what an expected answer lost by.
    pub fn explain_text(&self, latin: &str, left: &LeftContext, thai: &str) -> Option<Explanation> {
        self.decoder().explain(latin, left, Some(thai))
    }

    fn decoder(&self) -> Decoder<'_> {
        Decoder {
            lexicon: &self.lexicon,
            table: &self.table,
            weights: &self.weights,
            costs: &self.costs,
            memory: &self.memory,
        }
    }
}

impl Convert for Engine {
    fn convert(&self, latin: &str, left: &LeftContext) -> Conversion {
        self.decoder().convert(latin, left)
    }

    /// Remembers the words of `picked` that `over` does not have on the same letters, each
    /// under its letters and after the word before it in `picked` (any word, for the first),
    /// and forgets the words of `over` that `picked` does not have. The remembered words are
    /// lifted, between them, by what `picked` cost more than `over` plus
    /// `Weights::memory_margin`, so that after a second pick `picked` comes first; a first
    /// pick moves them `Weights::memory_once` of the way. Without `over`, each word is lifted
    /// to the margin and no further. A word the lexicon does not have, or whose range does
    /// not lie in `latin`, is not remembered.
    fn learn(&mut self, latin: &str, picked: &Candidate, over: Option<&Candidate>) {
        let has = |candidate: &Candidate, word: &CandidateWord| {
            candidate
                .words
                .iter()
                .any(|other| other.text == word.text && other.latin == word.latin)
        };
        let before = |words: &[CandidateWord], at: usize| {
            at.checked_sub(1)
                .map_or(String::new(), |at| words[at].text.clone())
        };
        let mut forgotten = 0.0;
        if let Some(over) = over {
            for (at, word) in over.words.iter().enumerate() {
                if has(picked, word) {
                    continue;
                }
                if let Some(letters) = latin.get(word.latin.clone()) {
                    forgotten += self
                        .memory
                        .forget(letters, &before(&over.words, at), &word.text);
                }
            }
        }
        let new: Vec<(&str, String, &str)> = (picked.words.iter().enumerate())
            .filter(|(_, word)| !over.is_some_and(|over| has(over, word)))
            .filter(|(_, word)| self.lexicon.find(&word.text).is_some())
            .filter_map(|(at, word)| {
                let letters = latin.get(word.latin.clone())?;
                Some((letters, before(&picked.words, at), word.text.as_str()))
            })
            .collect();
        if new.is_empty() {
            return;
        }
        let margin = self.weights.memory_margin.max(0.0);
        let once = self.weights.memory_once;
        let behind = match over {
            Some(over) if picked.cost.is_finite() && over.cost.is_finite() => {
                (picked.cost - over.cost - forgotten).max(0.0)
            }
            _ => 0.0,
        };
        let share = (behind + margin) / new.len() as f32;
        for (letters, before, text) in new {
            let top_up = match over {
                Some(_) => share,
                None => (margin - self.memory.lift(letters, &before, text)).max(0.0),
            };
            self.memory.record(letters, &before, text, top_up, once);
        }
    }

    fn export_memory(&self) -> String {
        self.memory.export()
    }

    /// Restores what `export_memory` wrote, keeping only entries whose words the lexicon
    /// has: a lexicon built again may have dropped some.
    fn import_memory(&mut self, text: &str) {
        self.memory.import(text);
        let lexicon = &self.lexicon;
        self.memory.retain(|before, text| {
            lexicon.find(text).is_some() && (before.is_empty() || lexicon.find(before).is_some())
        });
    }
}
