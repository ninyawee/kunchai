//! The real engine: a lexicon, the decoder's weights and the user's memory, behind `Convert`.
//! See docs/spec.md, "Decoder".

use crate::convert::{Candidate, Conversion, Convert, LeftContext};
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

    /// Records each word of the pick under the letters it was read from, and a pick of
    /// several words also as a whole under all of its letters. A word the lexicon does not
    /// have, or whose range does not lie in `latin`, is not recorded.
    fn learn(&mut self, latin: &str, picked: &Candidate, _over: Option<&Candidate>) {
        for word in &picked.words {
            let known = self.lexicon.find(&word.text).is_some();
            if let Some(letters) = latin.get(word.latin.clone()).filter(|_| known) {
                self.memory.record(letters, &word.text);
            }
        }
        if let [first, .., last] = picked.words.as_slice()
            && let Some(letters) = latin.get(first.latin.start..last.latin.end)
        {
            self.memory.record(letters, &picked.text);
        }
    }

    fn export_memory(&self) -> String {
        self.memory.export()
    }

    fn import_memory(&mut self, text: &str) {
        self.memory.import(text);
    }
}
